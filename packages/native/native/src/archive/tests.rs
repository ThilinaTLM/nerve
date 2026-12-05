use super::*;
use std::io::Write;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nerve-archive-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn tgz(path: &Path, build: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<File>>)) {
    let encoder =
        flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    build(&mut builder);
    builder.into_inner().unwrap().finish().unwrap();
}

fn add_file(b: &mut tar::Builder<flate2::write::GzEncoder<File>>, name: &str, data: &[u8]) {
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_entry_type(tar::EntryType::Regular);
    header.set_cksum();
    b.append_data(&mut header, name, data).unwrap();
}

fn run(archive: &Path, format: Format, entry: &str, out: &Path, max: u64) -> Result<u64, String> {
    extract_entry(
        &Request {
            archive,
            format,
            entry,
            destination: out,
            max_bytes: max,
        },
        &AtomicBool::new(false),
    )
}

#[test]
fn extracts_the_named_tgz_entry_and_nothing_else() {
    let d = dir("tgz");
    let a = d.join("a.tgz");
    tgz(&a, |b| {
        add_file(b, "pkg/include/x.h", b"header");
        add_file(b, "pkg/lib/libonnxruntime.so.1", b"library-bytes");
    });
    let out = d.join("out/libonnxruntime.so");
    assert_eq!(
        run(&a, Format::Tgz, "pkg/lib/libonnxruntime.so.1", &out, 100).unwrap(),
        13
    );
    assert_eq!(fs::read(&out).unwrap(), b"library-bytes");
    let names: Vec<_> = fs::read_dir(d.join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "no temporary files remain: {names:?}");
}

#[test]
fn missing_entry_and_prefix_matches_are_rejected() {
    let d = dir("missing");
    let a = d.join("a.tgz");
    tgz(&a, |b| add_file(b, "pkg/lib/libx.so", b"x"));
    let out = d.join("libx.so");
    assert!(
        run(&a, Format::Tgz, "lib/libx.so", &out, 100)
            .unwrap_err()
            .contains("not found")
    );
    assert!(run(&a, Format::Tgz, "pkg/lib", &out, 100).is_err());
    assert!(!out.exists());
}

#[test]
fn traversal_names_never_choose_the_destination() {
    let d = dir("traversal");
    let a = d.join("a.tgz");
    // Write the hostile name into the raw header; the builder API refuses `..`.
    let mut raw = tar::Header::new_gnu();
    raw.set_size(4);
    raw.set_mode(0o644);
    raw.set_entry_type(tar::EntryType::Regular);
    {
        let bytes = raw.as_old_mut();
        bytes.name[..9].copy_from_slice(b"../escape");
    }
    raw.set_cksum();
    tgz(&a, |b| b.append(&raw, &b"evil"[..]).unwrap());
    let out = d.join("safe/lib.so");
    run(&a, Format::Tgz, "../escape", &out, 100).unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"evil");
    assert!(!d.join("escape").exists());
}

#[test]
fn links_and_directories_are_not_regular_files() {
    let d = dir("links");
    let a = d.join("a.tgz");
    tgz(&a, |b| {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_mode(0o777);
        h.set_cksum();
        b.append_link(&mut h, "lib/libx.so", "/etc/passwd").unwrap();
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Directory);
        h.set_size(0);
        h.set_mode(0o755);
        h.set_cksum();
        b.append_data(&mut h, "lib/dir/", &b""[..]).unwrap();
    });
    let out = d.join("o");
    assert!(
        run(&a, Format::Tgz, "lib/libx.so", &out, 100)
            .unwrap_err()
            .contains("regular")
    );
    assert!(
        run(&a, Format::Tgz, "lib/dir/", &out, 100)
            .unwrap_err()
            .contains("regular")
    );
    assert!(!out.exists());
}

#[test]
fn oversize_entries_are_rejected_without_leaving_files() {
    let d = dir("oversize");
    let a = d.join("a.tgz");
    tgz(&a, |b| add_file(b, "big", &[7u8; 5000]));
    let out = d.join("big.out");
    assert!(
        run(&a, Format::Tgz, "big", &out, 4999)
            .unwrap_err()
            .contains("exceeds")
    );
    assert!(run(&a, Format::Tgz, "big", &out, 5000).is_ok());
    let leftovers = fs::read_dir(&d)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        })
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn replaces_an_existing_destination_atomically() {
    let d = dir("replace");
    let a = d.join("a.tgz");
    tgz(&a, |b| add_file(b, "f", b"new"));
    let out = d.join("f.out");
    fs::write(&out, b"old-longer").unwrap();
    run(&a, Format::Tgz, "f", &out, 10).unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"new");
}

#[test]
fn relative_destinations_and_cancellation_are_rejected() {
    let d = dir("args");
    let a = d.join("a.tgz");
    tgz(&a, |b| add_file(b, "f", b"x"));
    assert!(run(&a, Format::Tgz, "f", Path::new("rel/out"), 10).is_err());
    let cancelled = AtomicBool::new(true);
    let out = d.join("c.out");
    let r = extract_entry(
        &Request {
            archive: &a,
            format: Format::Tgz,
            entry: "f",
            destination: &out,
            max_bytes: 10,
        },
        &cancelled,
    );
    assert_eq!(r.unwrap_err(), CANCELLED);
    assert!(!out.exists());
}

fn zip_with(path: &Path, files: &[(&str, &[u8], u32)]) {
    let mut w = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, data, mode) in files {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(*mode);
        w.start_file(*name, options).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn extracts_a_zip_entry_and_rejects_symlinks_and_oversize() {
    let d = dir("zip");
    let a = d.join("a.zip");
    zip_with(&a, &[("pkg/lib/onnxruntime.dll", b"dll-bytes", 0o100644)]);
    {
        // Append a symlink entry to the same archive.
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&a)
            .unwrap();
        let mut w = zip::ZipWriter::new_append(file).unwrap();
        w.add_symlink(
            "pkg/lib/link.dll",
            "onnxruntime.dll",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        w.finish().unwrap();
    }
    let out = d.join("onnxruntime.dll");
    assert_eq!(
        run(&a, Format::Zip, "pkg/lib/onnxruntime.dll", &out, 100).unwrap(),
        9
    );
    assert_eq!(fs::read(&out).unwrap(), b"dll-bytes");
    let linked = d.join("l.dll");
    assert!(
        run(&a, Format::Zip, "pkg/lib/link.dll", &linked, 100)
            .unwrap_err()
            .contains("regular")
    );
    assert!(
        run(&a, Format::Zip, "pkg/lib/onnxruntime.dll", &linked, 5)
            .unwrap_err()
            .contains("exceeds")
    );
    assert!(
        run(&a, Format::Zip, "nope", &linked, 100)
            .unwrap_err()
            .contains("not found")
    );
    assert!(!linked.exists());
}

#[test]
fn temporary_names_are_unique_per_call() {
    let destination = Path::new("/tmp/model.bin");
    assert_ne!(temporary_path(destination), temporary_path(destination));
}
