//! Host integration test against the pinned model and native worker.
use inkboy_core::media;
use std::{env, fs, process::Command};

fn collection_fixture(collection: &std::path::Path) {
    let db = rusqlite::Connection::open(collection).unwrap();
    db.execute_batch("create table fields(ntid,ord,name);
        create table templates(ntid,ord,config);
        create table notes(id,mid,flds);
        create table cards(nid,ord);
        insert into fields values(1,0,'Word'),(1,1,'Sound');
        insert into templates values(1,0,
            cast('<!-- inkboy:v2:front=text(0);back=voice(@{Word},@{Sound},@{Word}) -->' as blob));").unwrap();
    for (i, fields) in [
        "长\x1f",
        "长\x1f",
        "<b>你好</b>\x1f",
        "Hello\x1f",
        "你好\x1f[sound:original.pcm.wav]",
    ]
    .iter()
    .enumerate()
    {
        db.execute(
            "insert into notes values(?,1,?)",
            rusqlite::params![i as i64, fields],
        )
        .unwrap();
        db.execute("insert into cards values(?,0)", [i as i64])
            .unwrap();
    }
    drop(db);
}

fn media_fixture(root: &std::path::Path) {
    let input = root.join("original.pcm.wav");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=31250:cl=mono",
                "-t",
                "0.1"
            ])
            .arg(&input)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
#[ignore = "set INKBOY_KOKORO to the output directory of setup-linux-x64.nu"]
fn offline_mandarin_cache() {
    let assets = std::path::PathBuf::from(env::var_os("INKBOY_KOKORO").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let collection = root.join("collection.anki2");
    collection_fixture(&collection);
    let snapshot = fs::read(&collection).unwrap();
    media_fixture(root);
    let readings = root.join("readings.json");
    fs::write(&readings, r#"{"长":["ㄔ","ㄤ","2","."]}"#).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_inkboy-tools"));
    cmd.arg("prepare-audio")
        .arg(&collection)
        .arg(root)
        .arg(root);
    cmd.arg("--kokoro")
        .arg(assets.join("kokoro-multi-lang-v1_1"))
        .arg("--kokoro-worker")
        .arg(assets.join("inkboy-kokoro"))
        .arg("--readings")
        .arg(&readings);
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .contains("2 synthesized); 1 unavailable; 4 referenced")
    );
    let output = root.join("inkboy/audio");
    assert_eq!(fs::read_dir(&output).unwrap().count(), 3);
    for text in ["长", "<b>你好</b>", "[sound:original.pcm.wav]"] {
        let key = media::cache_key(text.as_bytes(), 0, 0).unwrap();
        let audio = fs::read(output.join(format!("{key:016x}.pcm"))).unwrap();
        assert!(!audio.is_empty() && audio.len().is_multiple_of(2));
        assert_eq!(audio.iter().all(|&b| b == 0), text.starts_with("[sound:"));
    }
    let rerun = cmd.arg("--resume").output().unwrap();
    assert!(rerun.status.success());
    assert!(String::from_utf8_lossy(&rerun.stdout).contains("0 synthesized"));
    assert_eq!(snapshot, fs::read(collection).unwrap());
}
