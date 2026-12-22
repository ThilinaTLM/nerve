use serde_json::json;

use super::*;

fn small(status: &str) -> Value {
    json!({
        "id": "parakeet-tdt-110m-en", "kind": "transcription-model",
        "title": "Parakeet TDT 110M (English)", "license": "CC-BY-4.0",
        "status": status, "downloadBytes": 137_000_000u64,
        "totalDownloadBytes": 137_000_000u64, "languages": ["en"],
    })
}

#[test]
fn the_dictation_switch_turns_on_only_with_a_usable_model() {
    let model = local("parakeet-tdt-110m-en");
    let model = Some(&model);
    let off = [small("not_installed")];
    assert_eq!(dictation_switch(false, model, &off, true), (false, true));
    let installed = [small("installed")];
    assert_eq!(
        dictation_switch(false, model, &installed, false),
        (false, false)
    );
    let downloading = [small("downloading")];
    assert_eq!(
        dictation_switch(true, model, &downloading, false),
        (true, false)
    );
    let gpt = chatgpt("gpt-4o-transcribe");
    assert_eq!(
        dictation_switch(false, Some(&gpt), &[], false),
        (false, true)
    );
    assert_eq!(dictation_switch(true, Some(&gpt), &[], true), (true, false));
}

#[test]
fn the_notice_asks_to_connect_or_download() {
    let gpt = chatgpt("gpt-4o-transcribe");
    assert!(matches!(
        dictation_notice(Some(&gpt), &[], Some(false)),
        Some(Notice::Connect)
    ));
    assert!(dictation_notice(Some(&gpt), &[], None).is_none());
    let model = local("parakeet-tdt-110m-en");
    let packs = [small("failed")];
    assert!(matches!(
        dictation_notice(Some(&model), &packs, Some(true)),
        Some(Notice::Download(_))
    ));
    assert_eq!(local_name(&packs[0]), "Parakeet TDT 110M");
}

#[test]
fn hints_are_normalised_and_checked() {
    assert_eq!(
        parse_languages(" EN \nzh-TW\nen\n"),
        Ok(vec!["en".into(), "zh-tw".into()])
    );
    assert!(
        parse_languages("english")
            .unwrap_err()
            .contains("ISO-style")
    );
    assert_eq!(
        parse_vocabulary(" Nerve \nCodex CLI\nnerve\n"),
        Ok(vec!["Nerve".into(), "Codex CLI".into()])
    );
    assert!(parse_vocabulary("bad<term").is_err());
    assert_eq!(
        uncovered(&["en".into(), "fr".into()], Some(&small("installed"))),
        ["fr"]
    );
}

#[test]
fn the_speech_engine_follows_what_is_installed() {
    let pack =
        |id: &str, status: &str| json!({ "id": id, "kind": "speech-model", "status": status });
    let packs = [pack("a", "not_installed"), pack("b", "installed")];
    assert_eq!(
        engine_after_change(&Value::Null, &packs),
        Some(json!({ "kind": "local", "pack": "b" }))
    );
    assert_eq!(engine_after_change(&json!({ "pack": "b" }), &packs), None);
    let none = [pack("a", "not_installed")];
    assert_eq!(
        engine_after_change(&json!({ "pack": "gone" }), &none),
        Some(Value::Null)
    );
    assert_eq!(engine_after_change(&Value::Null, &none), None);
}
