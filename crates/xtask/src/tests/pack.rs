use super::*;

#[test]
fn a_platform_package_installs_on_its_platform_only() {
    let server = platform_manifest(Kind::Server, "linux-arm64-gnu").expect("manifest");
    assert_eq!(server["name"], "@nervekit/server-linux-arm64-gnu");
    assert_eq!(
        (&server["os"], &server["cpu"], &server["libc"]),
        (&json!(["linux"]), &json!(["arm64"]), &json!(["glibc"]))
    );
    let web = platform_manifest(Kind::Web, "linux-x64").expect("manifest");
    assert_eq!(web["libc"], Value::Null);
    let mac = platform_manifest(Kind::Gpui, "darwin-x64").expect("manifest");
    assert_eq!(mac["libc"], Value::Null);
    assert!(platform_manifest(Kind::Web, "darwin-x64").is_err());
}

#[test]
fn the_launchers_pin_every_platform_package_they_start() {
    assert_eq!(launcher_dependencies("desktop").len(), 12);
    assert_eq!(launcher_dependencies("server").len(), 6);
    assert_eq!(launcher_dependencies("web").len(), 4);
}
