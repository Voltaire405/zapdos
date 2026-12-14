//! Recorrido local con Tauri real, una identidad desechable y una aplicación de prueba.
#![cfg(target_os = "macos")]

use serde_json::json;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::time::Duration;
use tauri::test::{mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::UpdaterExt;

#[test]
#[ignore = "requiere el CLI de Tauri de app/ui"]
fn signed_update() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let exe = "Zapdos.app/Contents/MacOS/zapdos";
    fs::create_dir_all(root.join("Zapdos.app/Contents/MacOS")).unwrap();
    fs::write(root.join(exe), "nueva").unwrap();
    let cli =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/node_modules/.bin/tauri");
    let run = |cmd: &std::path::Path, args: &[&str]| {
        let out = Command::new(cmd)
            .current_dir(root)
            .args(args)
            .env_remove("TAURI_SIGNING_PRIVATE_KEY")
            .env_remove("TAURI_SIGNING_PRIVATE_KEY_PATH")
            .env("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")
            .output()
            .unwrap();
        assert!(out.status.success(), "Falló la preparación del paquete");
    };
    run(
        "/usr/bin/tar".as_ref(),
        &[
            "--no-mac-metadata",
            "--no-xattrs",
            "-czf",
            "app.tar.gz",
            "Zapdos.app",
        ],
    );
    run(&cli, &["signer", "generate", "--ci", "-w", "test.key"]);
    run(
        &cli,
        &[
            "signer",
            "sign",
            "-f",
            "test.key",
            "--app-version",
            "1.0.0",
            "app.tar.gz",
        ],
    );
    fs::write(root.join(exe), "anterior").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let manifest = json!({
        "version": "1.0.0",
        "platforms": { (format!("darwin-{}", std::env::consts::ARCH)): {
            "signature": fs::read_to_string(root.join("app.tar.gz.sig")).unwrap().trim(),
            "url": format!("{base}/app.tar.gz")
        }}
    });
    let payloads = [
        manifest.to_string().into_bytes(),
        fs::read(root.join("app.tar.gz")).unwrap(),
    ];
    let server = std::thread::spawn(move || {
        for bytes in payloads {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            stream.write_all(&bytes).unwrap();
        }
    });
    let mut context = mock_context(noop_assets());
    context.config_mut().plugins.0.insert(
        "updater".into(),
        json!({
            "pubkey": fs::read_to_string(root.join("test.key.pub")).unwrap().trim(),
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true,
            "endpoints": [format!("{base}/latest.json")]
        }),
    );
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap();
    let updater = app
        .updater_builder()
        .executable_path(root.join(exe))
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let update = tauri::async_runtime::block_on(updater.check())
        .unwrap()
        .unwrap();
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {})).unwrap();
    server.join().unwrap();
    let mut wrong = update.clone();
    wrong.version = "1.0.1".into();
    assert!(wrong.install(&bytes).is_err());
    assert!(update.install(b"alterado").is_err());
    assert_eq!(fs::read_to_string(root.join(exe)).unwrap(), "anterior");
    update.install(bytes).unwrap();
    assert_eq!(fs::read_to_string(root.join(exe)).unwrap(), "nueva");
    let mut old = manifest;
    old["version"] = json!("0.0.1");
    assert!(updater.restore_update(old).unwrap().is_none());
}
