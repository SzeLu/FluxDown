//! 删除任务、清除文件与失败回收。

use super::*;

#[cfg(feature = "plugins")]
#[tokio::test]
async fn download_failure_diagnostics_flush_unreported_failures_and_forget_deleted_tasks() {
    let (mut mgr, _retries) = diagnostic_manager(&[
        ("already-warned", "first failure"),
        ("at-shutdown", "second failure"),
        ("deleted-one", "deleted failure"),
        ("deleted-batch", "deleted batch failure"),
    ])
    .await;
    let mut events = mgr.take_plugin_retry_rx().expect("plugin events");
    let log = FailureDiagnosticLog::default();
    let _subscriber = log.capture();

    let now = tokio::time::Instant::now();
    for (task_id, deadline) in [
        ("already-warned", now),
        ("at-shutdown", now + Duration::from_secs(3600)),
        ("deleted-one", now + Duration::from_secs(3600)),
        ("deleted-batch", now + Duration::from_secs(3600)),
    ] {
        mgr.defer_failure_diagnostic(
            task_id,
            1,
            vec![tokio::spawn(std::future::pending::<()>())],
            deadline,
        );
    }
    mgr.handle_plugin_retry_event(next_diagnostic_event(&mut events).await)
        .await;
    mgr.delete_task("deleted-one", false)
        .await
        .expect("delete one");
    let batch = mgr
        .delete_tasks_batch(&["deleted-batch".to_owned()], false)
        .await
        .expect("delete batch");
    assert_eq!((batch.deleted, batch.failed), (1, 0));
    assert_eq!(mgr.pending_failure_diagnostics.len(), 2);

    mgr.shutdown().await;
    assert!(mgr.pending_failure_diagnostics.is_empty());
    let logs = log.text();
    assert_eq!(
        logs.matches("plugin retry decision pending").count(),
        2,
        "{logs}"
    );
    for expected in [
        "already-warned",
        "at-shutdown",
        "second failure",
        "shutdown",
    ] {
        assert!(logs.contains(expected), "{logs}");
    }
    for unexpected in ["deleted-one", "deleted-batch", "download failed"] {
        assert!(!logs.contains(unexpected), "{logs}");
    }
}

#[tokio::test]
async fn probe_artifact_reports_deleted_file_as_missing() {
    let dir = unique_filetrack_test_dir("probe_deleted");
    std::fs::create_dir_all(&dir).expect("create test dir");
    let file = dir.join("movie.mp4");
    std::fs::write(&file, b"data").expect("write test file");
    std::fs::remove_file(&file).expect("delete test file");

    assert_eq!(probe_artifact(&file).await, Some((true, false)));

    if let Err(error) = std::fs::remove_dir_all(&dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        // Windows 上 DB 句柄可能仍持有目录；清理不改变行为断言结果。
        crate::logger::report_warning("download-manager-test", "remove test directory", &error);
    }
}

#[tokio::test]
async fn pr1241_remaining_cleanup_removes_only_owned_partial_files() {
    let dir = unique_filetrack_test_dir("unfinished_cleanup");
    std::fs::create_dir_all(&dir).unwrap();
    let save_dir = dir.to_string_lossy();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    insert_task_at_status(&db, "paused", &save_dir, "movie.mp4", 2).await;
    insert_task_at_status(&db, "failed", &save_dir, "unstarted.bin", 4).await;
    insert_task_at_status(&db, "completed", &save_dir, "completed.bin", 3).await;
    insert_task_at_status(&db, "active", &save_dir, "active.bin", 1).await;
    db.record_http_partial("paused", "movie.mp4.fdownloading")
        .await
        .unwrap();
    db.record_audio_output("paused", "movie.audio.m4a")
        .await
        .unwrap();
    db.record_audio_partial("paused", "movie.audio.m4a.fdownloading")
        .await
        .unwrap();
    db.add_task_artifact("paused", "published.txt")
        .await
        .unwrap();
    let removes = ["movie.mp4.fdownloading", "movie.audio.m4a.fdownloading"];
    let preserves = [
        "movie.mp4",
        "movie.audio.m4a",
        "published.txt",
        "unstarted.bin.fdownloading",
        "completed.bin",
        "active.bin.fdownloading",
    ];
    for name in removes.into_iter().chain(preserves) {
        std::fs::write(dir.join(name), name).unwrap();
    }
    let mut manager = sched_manager(&db, 1);
    let ids = ["paused", "failed", "completed", "active"].map(str::to_owned);
    let outcome = manager.delete_unfinished_tasks(&ids).await.unwrap();
    assert_eq!(
        (outcome.deleted, outcome.failed, outcome.skipped),
        (2, 0, 2)
    );
    for id in ["paused", "failed"] {
        assert!(db.load_task_by_id(id).await.unwrap().is_none(), "{id}");
    }
    for (id, status) in [("completed", 3), ("active", 1)] {
        assert_eq!(
            db.load_task_by_id(id).await.unwrap().unwrap().status,
            status
        );
    }
    for name in removes {
        assert!(!dir.join(name).exists(), "{name}");
    }
    for name in preserves {
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), name.as_bytes());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn pr1241_remaining_cleanup_removes_bt_staging_not_published_payload() {
    let dir = unique_filetrack_test_dir("unfinished_bt_cleanup");
    std::fs::create_dir_all(&dir).unwrap();
    let save_dir = dir.to_string_lossy();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let id = "paused-bt";
    db.insert_task(
        id,
        "magnet:?xt=urn:btih:0123456789012345678901234567890123456789",
        "payload.bin",
        &save_dir,
        1,
        0,
        "",
        "",
        "",
        0,
    )
    .await
    .unwrap();
    db.update_task_status(id, 2, "").await.unwrap();
    let stage = bt_downloader::bt_stage_dir(&save_dir, id);
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(stage.join("payload.bin"), b"partial").unwrap();
    let published = dir.join("payload.bin");
    std::fs::write(&published, b"published").unwrap();
    let outcome = sched_manager(&db, 1)
        .delete_unfinished_tasks(&[id.into()])
        .await
        .unwrap();
    assert_eq!((outcome.deleted, outcome.failed), (1, 0));
    assert!(!stage.exists());
    assert_eq!(std::fs::read(published).unwrap(), b"published");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn bt_delete_discards_armed_parked_output_without_publishing() {
    use bt_downloader::{FlatCompletionPaths, FlatFileStamp, FlatMoveDir};

    for (batch, delete_files) in [(false, true), (true, true), (false, false), (true, false)] {
        let dir = tempfile::tempdir().unwrap();
        let save_dir = dir.path().to_str().unwrap();
        let db = Db::connect("sqlite::memory:").await.unwrap();
        let id = "parked";
        let name = "payload.bin";
        insert_flat_delete_test_task(&db, id, save_dir, name, 2).await;
        let stage = bt_downloader::bt_stage_dir(save_dir, id);
        std::fs::create_dir_all(&stage).unwrap();
        let observed = "observed.bin";
        let foreign = "foreign.bin";
        let mut intents = HashMap::new();
        for (public_name, source) in [
            (name, "source.bin"),
            (observed, "observed-source.bin"),
            (foreign, "foreign-source.bin"),
        ] {
            let token = uuid::Uuid::new_v4();
            let path = if public_name == name {
                stage.join(format!(".fluxdown-bt-publish-{token}"))
            } else {
                dir.path().join(public_name)
            };
            std::fs::write(&path, b"torrent bytes").unwrap();
            let stamp = FlatFileStamp::read(&path).unwrap().unwrap();
            if public_name == foreign {
                std::fs::rename(&path, path.with_extension("old")).unwrap();
                std::fs::write(&path, b"unrelated").unwrap();
            }
            intents.insert(
                public_name,
                serde_json::json!({
                    "token": token.as_bytes(),
                    "source": source,
                    "staged": stamp,
                    "ready": stamp,
                    "storage": {
                        "save": FlatMoveDir::read(dir.path()).unwrap(),
                        "stage": FlatMoveDir::read(&stage).unwrap(),
                    }
                }),
            );
        }
        let key = FlatCompletionPaths::config_key(id);
        let journal = serde_json::json!({
            "info_hash": "0123456789012345678901234567890123456789",
            "names": {"internal/payload.bin": name},
            "private_publications": intents,
        });
        db.set_config(&key, &journal.to_string()).await.unwrap();

        let mut manager = sched_manager(&db, 1);
        let ids = [id.to_owned()];
        if batch {
            let outcome = if delete_files {
                manager.delete_tasks_batch(&ids, true).await
            } else {
                manager.delete_unfinished_tasks(&ids).await
            }
            .unwrap();
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task(id, delete_files).await.unwrap();
        }
        assert!(
            !dir.path().join(name).exists(),
            "parked output was published"
        );
        if delete_files {
            assert!(!dir.path().join(observed).exists());
        } else {
            assert_eq!(
                std::fs::read(dir.path().join(observed)).unwrap(),
                b"torrent bytes"
            );
        }
        assert_eq!(
            std::fs::read(dir.path().join(foreign)).unwrap(),
            b"unrelated"
        );
        assert!(!stage.exists());
        assert!(db.load_task_by_id(id).await.unwrap().is_none());
        assert!(db.get_config(&key).await.unwrap().is_none());
    }
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn bt_delete_unlinks_only_owned_allowed_flat_outputs_and_plugin_artifacts() {
    use bt_downloader::{FlatCompletionPaths, FlatFileStamp};

    for batch in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let save_dir = dir.path().to_str().unwrap();
        let db = Db::connect("sqlite::memory:").await.unwrap();
        let id = "published";
        let main = "main.bin";
        let artifact = "artifact.bin";
        let plugin = "plugin.txt";
        let owned = "owned.bin";
        let protected = "protected.bin";
        let reserved = "reserved.bin";
        insert_flat_delete_test_task(&db, id, save_dir, main, 3).await;
        insert_task_at_status(&db, "retained", save_dir, protected, 3).await;
        for name in [artifact, plugin] {
            db.add_task_artifact(id, name).await.unwrap();
        }

        let mut published = HashMap::new();
        for name in [main, artifact, owned, protected, reserved] {
            let path = dir.path().join(name);
            std::fs::write(&path, b"torrent bytes").unwrap();
            published.insert(name, FlatFileStamp::read(&path).unwrap().unwrap());
            if matches!(name, "main.bin" | "artifact.bin") {
                // Keep the old object alive so this fixture cannot reuse its file ID.
                std::fs::rename(&path, path.with_extension("old")).unwrap();
                std::fs::write(&path, b"foreign").unwrap();
            }
        }
        std::fs::write(dir.path().join(plugin), b"plugin bytes").unwrap();
        let key = FlatCompletionPaths::config_key(id);
        let journal = serde_json::json!({
            "info_hash": "0123456789012345678901234567890123456789",
            "names": {"internal/main.bin": main, "internal/artifact.bin": artifact},
            "published_files": published,
        });
        db.set_config(&key, &journal.to_string()).await.unwrap();

        let mut manager = sched_manager(&db, 1);
        lock_reserved(&manager.reserved_temp_paths).insert(download_temp_path(save_dir, reserved));
        if batch {
            let outcome = manager
                .delete_tasks_batch(&[id.to_owned()], true)
                .await
                .unwrap();
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task(id, true).await.unwrap();
        }
        for name in [main, artifact] {
            assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), b"foreign");
        }
        for name in [protected, reserved] {
            assert_eq!(
                std::fs::read(dir.path().join(name)).unwrap(),
                b"torrent bytes"
            );
        }
        for name in [owned, plugin] {
            assert!(!dir.path().join(name).exists(), "{name} survived deletion");
        }
        assert!(db.load_task_by_id(id).await.unwrap().is_none());
        assert!(db.get_config(&key).await.unwrap().is_none());
    }
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn bt_record_only_deletion_cannot_discard_an_armed_output_retirement() {
    use bt_downloader::{FlatCompletionPaths, FlatFileStamp, FlatMoveDir};

    let root = tempfile::tempdir().unwrap();
    let save_dir = root.path().to_str().unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let id = "armed-output-delete";
    let name = "main.bin";
    insert_flat_delete_test_task(&db, id, save_dir, name, 3).await;
    let token = uuid::Uuid::new_v4();
    let tombstone = root
        .path()
        .join(format!(".fluxdown-bt-output-retired-{token}"));
    std::fs::write(&tombstone, b"torrent payload").unwrap();
    let key = FlatCompletionPaths::config_key(id);
    let journal = serde_json::json!({
        "info_hash": "fixture",
        "names": {"main.bin": name},
        "output_retirement": {
            "name": name,
            "token": token.as_bytes(),
            "parent": FlatMoveDir::read(root.path()).unwrap(),
            "entry": FlatFileStamp::read(&tombstone).unwrap().unwrap(),
            "settled": false
        }
    })
    .to_string();
    db.set_config(&key, &journal).await.unwrap();

    let mut manager = sched_manager(&db, 1);
    assert!(manager.delete_task(id, false).await.is_err());
    let outcome = manager
        .delete_tasks_batch(&[id.to_owned()], false)
        .await
        .unwrap();
    assert_eq!((outcome.deleted, outcome.failed), (0, 1));
    assert_eq!(
        db.get_config(&key).await.unwrap().as_deref(),
        Some(journal.as_str())
    );
    assert!(db.load_task_by_id(id).await.unwrap().is_some());
    assert_eq!(std::fs::read(&tombstone).unwrap(), b"torrent payload");
    assert!(!root.path().join(name).exists());
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn bt_delete_preserves_files_and_records_when_flat_journal_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let save_dir = dir.path().to_str().unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let id = "corrupt";
    let name = "main.bin";
    insert_flat_delete_test_task(&db, id, save_dir, name, 3).await;
    let key = bt_downloader::FlatCompletionPaths::config_key(id);
    db.set_config(&key, "{").await.unwrap();
    let output = dir.path().join(name);
    std::fs::write(&output, b"unverified").unwrap();

    let mut manager = sched_manager(&db, 1);
    let task = db.load_task_by_id(id).await.unwrap().unwrap();
    assert!(manager.bt_move_names(&task, true).await.is_err());
    assert!(manager.delete_task(id, true).await.is_err());
    insert_task_at_status(&db, "sibling", save_dir, "sibling.bin", 4).await;
    let outcome = manager
        .delete_tasks_batch(&[id.to_owned(), "sibling".to_owned()], true)
        .await
        .unwrap();
    assert_eq!((outcome.deleted, outcome.failed), (1, 1));
    assert!(db.load_task_by_id(id).await.unwrap().is_some());
    assert_eq!(db.get_config(&key).await.unwrap().as_deref(), Some("{"));
    assert_eq!(std::fs::read(output).unwrap(), b"unverified");
}

/// 下载中的种子只有未避开重名的候选名：不妨碍同名的已完成任务删掉自己的文件。
/// 完成哨兵或平铺记录里有这个名字时归种子：文件是它移出来的，不能跟着旧任务删掉，
/// 即使续跑已把 `file_name` 写回种子原名。
#[tokio::test]
async fn an_unfinished_torrent_does_not_claim_a_finished_file()
-> Result<(), Box<dyn std::error::Error>> {
    let sentinel = ("bt_completion_top_torrent", "movie.mkv");
    let flat = (
        "bt_completion_flat_torrent",
        r#"{"info_hash":"","names":{"m.mkv":"movie.mkv"}}"#,
    );
    for (batch, name, record) in [
        (false, "movie.mkv", None),
        (true, "movie.mkv", None),
        (false, "original", Some(sentinel)),
        (true, "original", Some(sentinel)),
        (false, "original", Some(flat)),
        (true, "original", Some(flat)),
    ] {
        let dir = tempfile::tempdir()?;
        let save_dir = dir.path().to_str().ok_or("utf-8 path")?;
        let db = Db::connect("sqlite::memory:").await?;
        insert_task_at_status(&db, "done", save_dir, "movie.mkv", 3).await;
        insert_flat_delete_test_task(&db, "torrent", save_dir, name, 4).await;
        db.update_task_progress("torrent", 100).await?;
        if let Some((key, value)) = record {
            db.set_config(key, value).await?;
        }
        let output = dir.path().join("movie.mkv");
        std::fs::write(&output, b"finished")?;
        let mut manager = sched_manager(&db, 1);
        if batch {
            let outcome = manager
                .delete_tasks_batch(&["done".to_owned()], true)
                .await?;
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task("done", true).await?;
        }
        assert_eq!(
            output.exists(),
            record.is_some(),
            "batch={batch} {record:?}"
        );
        assert!(db.load_task_by_id("torrent").await?.is_some());
    }
    Ok(())
}

/// 种子目录里还有别的任务的文件：不能整个删掉，做种与记录也保持原样。
#[tokio::test]
async fn a_torrent_folder_used_by_another_task_is_not_deleted()
-> Result<(), Box<dyn std::error::Error>> {
    for batch in [false, true] {
        let dir = tempfile::tempdir()?;
        let save_dir = dir.path().to_string_lossy().into_owned();
        let folder = dir.path().join("Show");
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("episode.mkv"), b"torrent")?;
        std::fs::write(folder.join("other.bin"), b"another task")?;
        let db = Db::connect("sqlite::memory:").await?;
        db.insert_task(
            "bt",
            "torrent-file://show",
            "Show",
            &save_dir,
            1,
            7,
            "",
            "",
            "",
            0,
        )
        .await?;
        db.update_task_status("bt", 3, "").await?;
        insert_task_at_status(&db, "http", &folder.to_string_lossy(), "other.bin", 3).await;

        let mut manager = sched_manager(&db, 1);
        let ids = ["bt".to_owned(), "http".to_owned()];
        if batch {
            let outcome = manager.delete_tasks_batch(&ids[..1], true).await?;
            assert_eq!((outcome.deleted, outcome.failed), (0, 1));
        } else {
            assert!(matches!(
                manager.delete_task("bt", true).await,
                Err(DeleteTaskError::Cleanup(_))
            ));
        }
        assert!(db.load_task_by_id("bt").await?.is_some());
        assert_eq!(std::fs::read(folder.join("episode.mkv"))?, b"torrent");
        assert_eq!(std::fs::read(folder.join("other.bin"))?, b"another task");

        // 两个任务一起删时没有别人的文件，目录照常删除。
        let outcome = manager.delete_tasks_batch(&ids, true).await?;
        assert_eq!((outcome.deleted, outcome.failed), (2, 0));
        assert!(!folder.try_exists()?);
    }
    Ok(())
}

/// 同名的「稍后下载」任务没写过文件：删除已完成任务时文件要真的删掉。
#[tokio::test]
async fn a_task_that_never_ran_does_not_protect_a_finished_file()
-> Result<(), Box<dyn std::error::Error>> {
    for batch in [false, true] {
        let dir = tempfile::tempdir()?;
        let save_dir = dir.path().to_string_lossy().into_owned();
        let output = dir.path().join("movie.mp4");
        std::fs::write(&output, b"video")?;
        let db = Db::connect("sqlite::memory:").await?;
        insert_task_at_status(&db, "done", &save_dir, "movie.mp4", 3).await;
        insert_task_at_status(&db, "later", &save_dir, "movie.mp4", 2).await;

        let mut manager = sched_manager(&db, 1);
        if batch {
            let outcome = manager
                .delete_tasks_batch(&["done".to_owned()], true)
                .await?;
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task("done", true).await?;
        }
        assert!(!output.try_exists()?, "batch={batch}");
        assert!(db.load_task_by_id("later").await?.is_some());
    }
    Ok(())
}

#[tokio::test]
async fn offline_renewal_clears_pair_checkpoint_without_unlinking_unowned_video_partial() {
    let dir = unique_filetrack_test_dir("offline_pair_ownership");
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let id = "offline-pair";
    insert_task_at_status(&db, id, &dir.to_string_lossy(), "file.bin", 4).await;
    db.set_task_unattended(id).await.unwrap();
    db.update_task_status(id, 4, "HTTP 403").await.unwrap();
    db.update_task_progress(id, 5).await.unwrap();
    db.save_audio_url(id, "https://example.com/old-audio")
        .await
        .unwrap();
    let video = dir.join("file.bin");
    std::fs::write(&video, b"video").unwrap();
    db.record_dash_pair_video_output(id, &video, 5, "")
        .await
        .unwrap();
    db.record_audio_partial(id, "file.audio.m4a.fdownloading")
        .await
        .unwrap();
    db.insert_segments(id, &[(0, 0, 15)]).await.unwrap();
    db.update_segment_progress(id, 0, 4).await.unwrap();
    let unrelated = dir.join("file.bin.fdownloading");
    let audio = dir.join("file.audio.m4a.fdownloading");
    std::fs::write(&unrelated, b"someone else's file").unwrap();
    std::fs::write(&audio, b"old audio").unwrap();
    db.checkpoint_audio_partial(id, &audio).await.unwrap();

    let mut manager = sched_manager(&db, 1);
    let _progress = manager.take_progress_rx().unwrap();
    occupy_slot(&mut manager, "another-task", 0, MAIN_QUEUE_ID, false);
    let new_source = |url: &str| crate::model::OfflineDeliverySource {
        url: url.into(),
        headers: HashMap::new(),
        domain: Some(crate::model::OfflineDeliveryDomain {
            id: Some(url.to_owned()),
        }),
    };
    let stale = manager
        .renew_offline_delivery(
            id,
            1,
            Some(new_source("https://example.com/new-video")),
            Some(new_source("https://example.com/new-audio")),
        )
        .await;
    assert_eq!(stale.unwrap(), OfflineRenewalOutcome::TargetChanged);
    assert_eq!(db.load_segments(id).await.unwrap()[0].downloaded_bytes, 4);
    assert_eq!(std::fs::read(&audio).unwrap(), b"old audio");

    std::fs::rename(&audio, dir.join("previous-audio")).unwrap();
    std::fs::write(&audio, b"unrelated").unwrap();
    assert_eq!(
        manager
            .renew_offline_delivery(
                id,
                1,
                None,
                Some(new_source("https://example.com/new-audio"))
            )
            .await
            .unwrap(),
        OfflineRenewalOutcome::TargetChanged
    );
    assert_eq!(std::fs::read(&audio).unwrap(), b"unrelated");
    assert_eq!(db.load_segments(id).await.unwrap()[0].downloaded_bytes, 4);
    std::fs::remove_file(&audio).unwrap();
    std::fs::rename(dir.join("previous-audio"), &audio).unwrap();
    db.checkpoint_audio_partial(id, &audio).await.unwrap();

    // Replace the video with an identically sized file and preserve its
    // mtime, so neither length nor mtime can detect the substitution.
    let modified = std::fs::metadata(&video).unwrap().modified().unwrap();
    std::fs::rename(&video, dir.join("original.bin")).unwrap();
    std::fs::write(&video, b"other").unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&video)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let invalid = manager
        .renew_offline_delivery(
            id,
            1,
            None,
            Some(new_source("https://example.com/new-audio")),
        )
        .await;
    assert_eq!(invalid.unwrap(), OfflineRenewalOutcome::TargetChanged);
    assert_eq!(db.load_segments(id).await.unwrap()[0].downloaded_bytes, 4);
    assert_eq!(std::fs::read(&audio).unwrap(), b"old audio");

    let outcome = manager
        .renew_offline_delivery(
            id,
            1,
            Some(new_source("https://example.com/new-video")),
            Some(new_source("https://example.com/new-audio")),
        )
        .await
        .unwrap();
    assert_eq!(outcome, OfflineRenewalOutcome::Renewed);
    let task = db.load_task_by_id(id).await.unwrap().unwrap();
    assert_eq!(task.file_clear_state, FileClearState::RestartPending);
    assert_eq!(task.downloaded_bytes, 0);
    assert!(
        db.get_config(&format!("hls_resume_{id}"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(db.load_segments(id).await.unwrap().is_empty());
    assert_eq!(std::fs::read(video).unwrap(), b"other");
    assert_eq!(std::fs::read(unrelated).unwrap(), b"someone else's file");
    assert!(!audio.exists());
    db.update_task_status(id, 4, "HTTP status 503")
        .await
        .unwrap();
    let target = db.offline_renewal_target(id).await.unwrap().unwrap();
    assert!(!target.audio_only);
    assert_eq!(target.failure_revision, 2);
    assert_eq!(
        target.domain.unwrap().id.as_deref(),
        Some("https://example.com/new-video")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn offline_renewal_cleanup_replays_only_the_committed_audio_version() {
    let dir = FiletrackTestDir::new("renew_cleanup");
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for id in ["retry", "replaced", "already-gone"] {
        insert_task_at_status(&db, id, &dir.0.to_string_lossy(), "video.bin", 4).await;
        db.set_task_unattended(id).await.unwrap();
        db.update_task_status(id, 4, "HTTP 403").await.unwrap();
        let path = dir.0.join(format!("{id}.m4a.fdownloading"));
        std::fs::write(&path, b"old").unwrap();
        let version = crate::file_hash::PersistentFileVersion::capture(&path)
            .await
            .unwrap()
            .unwrap();
        let intent = serde_json::to_string(&(&path, version)).unwrap();
        assert!(
            db.reset_offline_delivery(
                id,
                1,
                "https://host/v",
                "https://host/a",
                "[]",
                Some((17, &intent))
            )
            .await
            .unwrap()
        );
        if id == "replaced" {
            std::fs::rename(&path, dir.0.join("old")).unwrap();
            std::fs::write(&path, b"new").unwrap();
            let mut manager = sched_manager(&db, 1);
            assert!(manager.rename_task(id, "renamed.bin").await.is_err());
            let destination = dir.0.join("moved");
            let patch = crate::task_edit::storage_move(&db, id, destination.to_str().unwrap())
                .await
                .unwrap()
                .unwrap();
            assert!(manager.begin_task_edit(patch).await.is_err());
            assert_eq!(db.offline_audio_cleanup(id).await.unwrap(), intent);
            assert_eq!(std::fs::read(&path).unwrap(), b"new");
            continue;
        }
        if id == "already-gone" {
            std::fs::remove_file(&path).unwrap();
        } else {
            let busy = crate::temp_file_guard::TempFileGuard::acquire(&path, "other")
                .await
                .unwrap();
            assert!(recover_offline_audio(&db, id).await.is_err());
            assert_eq!(db.offline_audio_cleanup(id).await.unwrap(), intent);
            drop(busy);
        }
        recover_offline_audio(&db, id).await.unwrap();
        recover_offline_audio(&db, id).await.unwrap();
        assert!(!path.exists());
        assert_eq!(
            db.load_task_by_id(id)
                .await
                .unwrap()
                .unwrap()
                .downloaded_bytes,
            17
        );
    }
}

#[tokio::test]
async fn delete_failure_keeps_record_and_never_reports_deleted() {
    let dir = unique_filetrack_test_dir("delete_failure");
    std::fs::create_dir_all(&dir).expect("create deletion fixture");
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    let mut progress = manager.take_progress_rx().expect("progress receiver");
    std::fs::create_dir_all(dir.join("single")).expect("create undeletable file target");
    std::fs::write(dir.join("single").join("payload"), b"keep").expect("write payload");
    insert_task_at_status(&db, "single", &dir.to_string_lossy(), "single", 3).await;
    let error = manager
        .delete_task("single", true)
        .await
        .expect_err("failed cleanup must be reported to the caller");
    assert!(
        matches!(error, DeleteTaskError::Cleanup(_)),
        "cleanup failure must be distinguishable from record failures: {error}"
    );
    assert!(!error.is_file_in_use());
    assert!(
        db.load_task_by_id("single").await.expect("load").is_some(),
        "failed cleanup must retain the task for retry"
    );
    assert_eq!(
        std::fs::read(dir.join("single").join("payload")).expect("payload preserved"),
        b"keep"
    );
    assert!(
        matches!(progress.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "failed deletion must not emit a deleted frame"
    );

    // 批量：清理失败的任务单独保留，其余照常删除，删除通知只含真正删掉的任务。
    std::fs::create_dir_all(dir.join("batch-bad")).expect("create undeletable file target");
    std::fs::write(dir.join("batch-bad").join("payload"), b"keep").expect("write payload");
    std::fs::write(dir.join("batch-ok"), b"product").expect("write product");
    for id in ["batch-bad", "batch-ok"] {
        insert_task_at_status(&db, id, &dir.to_string_lossy(), id, 3).await;
    }
    let outcome = manager
        .delete_tasks_batch(&["batch-bad".to_owned(), "batch-ok".to_owned()], true)
        .await
        .expect("batch delete");
    assert_eq!(
        outcome,
        BatchDeleteOutcome {
            deleted: 1,
            failed: 1,
            skipped: 0,
            files_in_use: false,
            shared_outputs_failed: 0,
        }
    );
    assert!(
        db.load_task_by_id("batch-bad")
            .await
            .expect("load")
            .is_some()
    );
    assert!(
        db.load_task_by_id("batch-ok")
            .await
            .expect("load")
            .is_none()
    );
    assert!(!dir.join("batch-ok").exists(), "completed product removed");
    assert_eq!(
        std::fs::read(dir.join("batch-bad").join("payload")).expect("payload preserved"),
        b"keep"
    );
    let notice = progress.try_recv().expect("one batch deletion notice");
    assert_eq!(notice.deleted_tasks, ["batch-ok"]);
    assert!(matches!(
        progress.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    drop(manager);
    drop(db);
    if let Err(error) = std::fs::remove_dir_all(&dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        crate::logger::report_warning(
            "download-manager-test",
            "remove deletion failure fixture",
            &error,
        );
    }
}

#[tokio::test]
async fn batch_delete_shared_output_only_after_its_last_reference_is_deleted() {
    let dir = FiletrackTestDir::new("batch_shared_output");
    let save_dir = dir.0.to_str().unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let mut manager = sched_manager(&db, 1);
    let mut progress = manager.take_progress_rx().unwrap();
    let blocked = dir.0.join("blocked-artifact");
    std::fs::create_dir(&blocked).unwrap();

    let shared = dir.0.join("shared.bin");
    std::fs::write(&shared, b"shared bytes").unwrap();
    insert_task_at_status(&db, "owner", save_dir, "shared.bin", 3).await;
    // A different spelling exercises the on-disk reuse guard as well as the DB lookup.
    let alias_dir = format!("{save_dir}/.");
    insert_task_at_status(&db, "duplicate", &alias_dir, "shared.bin", 1).await;
    assert!(
        db.complete_reused_file(
            "duplicate",
            (&alias_dir, "shared.bin"),
            12,
            &format!("sha256={}", "0".repeat(64)),
            crate::file_exists::ExistsDecision::None,
            &CancellationToken::new(),
        )
        .await
        .unwrap()
    );
    db.add_task_artifact("duplicate", "blocked-artifact")
        .await
        .unwrap();
    let ids = ["owner".to_owned(), "duplicate".to_owned()];
    let outcome = manager.delete_tasks_batch(&ids, true).await.unwrap();
    assert_eq!(
        (
            outcome.deleted,
            outcome.failed,
            outcome.shared_outputs_failed
        ),
        (1, 1, 0)
    );
    assert!(db.load_task_by_id("owner").await.unwrap().is_none());
    assert!(db.load_task_by_id("duplicate").await.unwrap().is_some());
    assert_eq!(std::fs::read(&shared).unwrap(), b"shared bytes");
    assert_eq!(progress.try_recv().unwrap().deleted_tasks, ["owner"]);

    // With no surviving references the original owner's output is removed normally.
    std::fs::remove_dir(&blocked).unwrap();
    insert_task_at_status(&db, "owner", save_dir, "shared.bin", 3).await;
    let outcome = manager.delete_tasks_batch(&ids, true).await.unwrap();
    assert_eq!(
        (
            outcome.deleted,
            outcome.failed,
            outcome.shared_outputs_failed
        ),
        (2, 0, 0)
    );
    assert!(!shared.exists());
}

#[tokio::test]
async fn batch_delete_shared_basename_removes_owned_partial_after_last_claim() {
    let dir = FiletrackTestDir::new("batch_shared_partial");
    let save_dir = dir.0.to_str().unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let mut manager = sched_manager(&db, 1);
    let name = "shared.bin";
    let output = dir.0.join(name);
    let partial = download_temp_path(save_dir, name);
    std::fs::write(&output, b"older complete download").unwrap();
    std::fs::write(&partial, b"paused replacement").unwrap();
    insert_task_at_status(&db, "owner", save_dir, name, 3).await;
    insert_task_at_status(&db, "replacement", save_dir, name, 2).await;
    db.record_http_partial(
        "replacement",
        partial.file_name().unwrap().to_str().unwrap(),
    )
    .await
    .unwrap();

    let ids = ["owner".to_owned(), "replacement".to_owned()];
    let outcome = manager.delete_tasks_batch(&ids, true).await.unwrap();
    assert_eq!(
        (
            outcome.deleted,
            outcome.failed,
            outcome.shared_outputs_failed
        ),
        (2, 0, 0)
    );
    assert!(!output.exists());
    assert!(
        !partial.exists(),
        "the stopped overwrite task owned this partial"
    );
}

#[tokio::test]
async fn batch_delete_db_failure_preserves_the_shared_output_and_its_records() {
    let dir = FiletrackTestDir::new("batch_shared_rollback");
    let save_dir = dir.0.to_str().unwrap();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let mut manager = sched_manager(&db, 1);
    let mut progress = manager.take_progress_rx().unwrap();
    let shared = dir.0.join("shared.bin");
    std::fs::write(&shared, b"shared bytes").unwrap();
    let ids = ["owner".to_owned(), "duplicate".to_owned()];
    for id in &ids {
        insert_task_at_status(&db, id, save_dir, "shared.bin", 3).await;
    }
    sqlx::query(
        "CREATE TRIGGER reject_shared_deletion BEFORE DELETE ON tasks
             WHEN OLD.id = 'duplicate' BEGIN SELECT RAISE(ABORT, 'injected error'); END",
    )
    .execute(db.pool())
    .await
    .unwrap();

    manager
        .delete_tasks_batch(&ids, true)
        .await
        .expect_err("record transaction rolled back");
    for id in &ids {
        assert!(db.load_task_by_id(id).await.unwrap().is_some());
    }
    assert_eq!(std::fs::read(shared).unwrap(), b"shared bytes");
    assert!(matches!(
        progress.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

/// 转封装途中被强杀的半成品随任务删除；别的任务的不动。
#[tokio::test]
async fn deleting_a_media_task_removes_its_mux_temp() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let save_dir = dir.to_string_lossy();
    let db = Db::connect("sqlite::memory:").await?;
    let mut manager = sched_manager(&db, 1);
    let other = dir.join(".other.mp4.mux.fdownloading");
    std::fs::write(&other, b"other")?;
    let playlist = "http://example.com/v.m3u8";
    for (id, url, batch) in [
        ("mux-single", playlist, false),
        ("mux-batch", playlist, true),
        ("mux-resolved", "http://example.com/watch", true),
    ] {
        db.insert_task(id, url, "v.mp4", &save_dir, 0, 0, "", "", "", 0)
            .await?;
        db.update_task_status(id, 4, "").await?;
        let temp = dir.join(format!(".{id}.mp4.mux.fdownloading"));
        std::fs::write(&temp, b"half")?;
        if batch {
            let outcome = manager.delete_tasks_batch(&[id.to_owned()], false).await?;
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task(id, false).await?;
        }
        assert!(!temp.exists(), "{id}");
    }
    assert!(other.exists());
    Ok(())
}

#[tokio::test]
async fn blocked_http_staging_does_not_prevent_task_deletion() {
    use sha2::{Digest, Sha256};

    let dir = unique_filetrack_test_dir("blocked_http_staging");
    std::fs::create_dir_all(&dir).expect("create deletion fixture");
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    for (id, batch) in [("staging-single", false), ("staging-batch", true)] {
        insert_task_at_status(&db, id, &dir.to_string_lossy(), "out.bin", 4).await;
        let key = hex::encode(Sha256::digest(id.as_bytes()));
        let occupied = dir.join(format!(".fluxdown-restart-{key}"));
        std::fs::write(&occupied, b"unrelated file").expect("occupy staging path");
        if batch {
            let outcome = manager
                .delete_tasks_batch(&[id.to_owned()], false)
                .await
                .expect("batch delete");
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task(id, false).await.expect("delete task");
        }
        assert!(db.load_task_by_id(id).await.expect("load task").is_none());
        assert_eq!(
            std::fs::read(&occupied).expect("read unrelated file"),
            b"unrelated file"
        );
    }
    std::fs::remove_dir_all(dir).expect("remove deletion fixture");
}

#[cfg(feature = "bt")]
#[tokio::test]
async fn unfinished_bt_move_preserves_parked_file_and_journals_on_delete() {
    let dir = tempfile::tempdir().expect("create torrent fixture");
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    let id = "parked-torrent";
    let save_dir = dir.path().to_str().expect("fixture directory");
    db.insert_task(
        id,
        "torrent-file://fixture.torrent",
        "main.bin",
        save_dir,
        1,
        7,
        "",
        crate::model::MAIN_QUEUE_ID,
        "",
        0,
    )
    .await
    .expect("insert torrent");
    db.update_task_status(id, 4, "").await.expect("fail move");
    let parked = dir.path().join(".fluxdown-bt-publish-test");
    std::fs::write(&parked, b"torrent").expect("park only copy");
    let move_key = crate::bt_move::journal_key(id);
    let ownership_key = format!("bt_completion_flat_{id}");
    db.set_config(&move_key, "move intent")
        .await
        .expect("store move");
    db.set_config(&ownership_key, "parked identity")
        .await
        .expect("store ownership");

    let error = manager
        .delete_task(id, true)
        .await
        .expect_err("unfinished move blocks deleting files");
    assert!(error.to_string().contains("move is unfinished"));
    insert_task_at_status(&db, "sibling", save_dir, "sibling.bin", 4).await;
    let outcome = manager
        .delete_tasks_batch(&[id.to_owned(), "sibling".to_owned()], true)
        .await
        .expect("batch delete");
    assert_eq!((outcome.deleted, outcome.failed), (1, 1));
    let outcome = manager
        .delete_unfinished_tasks(&[id.to_owned()])
        .await
        .expect("delete unfinished");
    assert_eq!((outcome.deleted, outcome.failed), (0, 1));
    assert!(db.load_task_by_id(id).await.unwrap().is_some());
    assert_eq!(
        db.get_config(&move_key).await.unwrap().as_deref(),
        Some("move intent")
    );
    assert_eq!(
        db.get_config(&ownership_key).await.unwrap().as_deref(),
        Some("parked identity")
    );
    assert_eq!(std::fs::read(parked).unwrap(), b"torrent");
}

/// 目标盘再也接不回来时，任务不能永远卡在列表里：仅删记录放行，两处的文件都不动。
#[cfg(feature = "bt")]
#[tokio::test]
async fn an_unfinished_bt_move_allows_removing_only_the_record() {
    let dir = tempfile::tempdir().expect("create torrent fixture");
    let save_dir = dir.path().to_str().expect("fixture directory");
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    for (id, batch) in [("single", false), ("batch", true)] {
        db.insert_task(
            id,
            "torrent-file://fixture.torrent",
            "main.bin",
            save_dir,
            1,
            7,
            "",
            crate::model::MAIN_QUEUE_ID,
            "",
            0,
        )
        .await
        .expect("insert torrent");
        db.update_task_status(id, 4, "").await.expect("fail move");
        let stage = crate::bt_downloader::bt_stage_dir(save_dir, id);
        std::fs::create_dir(&stage).expect("stage");
        std::fs::write(stage.join("main.bin"), b"partial").expect("staged data");
        let move_key = crate::bt_move::journal_key(id);
        let ownership_key = format!("bt_completion_flat_{id}");
        for key in [&move_key, &ownership_key] {
            db.set_config(key, "unreadable").await.expect("journal");
        }
        if batch {
            let outcome = manager
                .delete_tasks_batch(&[id.to_owned()], false)
                .await
                .expect("batch delete");
            assert_eq!((outcome.deleted, outcome.failed), (1, 0));
        } else {
            manager.delete_task(id, false).await.expect("delete record");
        }
        assert!(db.load_task_by_id(id).await.expect("load").is_none());
        for key in [&move_key, &ownership_key] {
            assert_eq!(db.get_config(key).await.expect("read journal"), None);
        }
        assert_eq!(
            std::fs::read(stage.join("main.bin")).expect("kept data"),
            b"partial"
        );
    }
}

/// 失败任务的文件名在本机不可能存在（组件超长，`remove_file` 返回
/// `InvalidFilename` 而非 `NotFound`）时，只删记录与连文件一起删都必须
/// 删掉任务行。临时路径被非空目录占住仍是真实清理失败，任务保留。
#[tokio::test]
async fn delete_failed_task_with_impossible_name_removes_record() {
    let dir = unique_filetrack_test_dir("impossible_name");
    std::fs::create_dir_all(&dir).expect("create deletion fixture");
    let probe = dir.join(format!("{}.fdownloading", "a".repeat(300)));
    let probe_error = std::fs::remove_file(&probe)
        .expect_err("impossible name must not resolve to an existing file");
    assert_eq!(
        probe_error.kind(),
        std::io::ErrorKind::InvalidFilename,
        "fixture must reproduce InvalidFilename, got {probe_error}"
    );

    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    let save_dir = dir.to_string_lossy();
    let impossible = "a".repeat(300);

    insert_task_at_status(&db, "record-only", &save_dir, &impossible, 4).await;
    manager
        .delete_task("record-only", false)
        .await
        .expect("impossible name must not block deleting the record");
    assert!(
        db.load_task_by_id("record-only")
            .await
            .expect("load")
            .is_none()
    );

    insert_task_at_status(&db, "with-files", &save_dir, &impossible, 4).await;
    db.add_task_artifact("with-files", &impossible)
        .await
        .expect("register artifact");
    manager
        .delete_task("with-files", true)
        .await
        .expect("impossible name must not block deleting task and files");
    assert!(
        db.load_task_by_id("with-files")
            .await
            .expect("load")
            .is_none()
    );

    for (id, delete_files) in [("batch-record", false), ("batch-files", true)] {
        insert_task_at_status(&db, id, &save_dir, &impossible, 4).await;
        if delete_files {
            db.add_task_artifact(id, &impossible)
                .await
                .expect("register artifact");
        }
        let outcome = manager
            .delete_tasks_batch(&[id.to_owned()], delete_files)
            .await
            .expect("batch delete");
        assert_eq!(
            outcome,
            BatchDeleteOutcome {
                deleted: 1,
                failed: 0,
                skipped: 0,
                files_in_use: false,
                shared_outputs_failed: 0,
            },
            "{id} delete_files={delete_files}"
        );
        assert!(
            db.load_task_by_id(id).await.expect("load").is_none(),
            "{id} row must be gone"
        );
    }

    // 两种删除方式均清理已归属的残片；真正的清理错误须保留记录。
    let blocked = "blocked.bin";
    let temp_path = std::path::PathBuf::from(format!(
        "{}{}",
        std::path::PathBuf::from(&*save_dir).join(blocked).display(),
        crate::path_guard::TEMP_EXT
    ));
    std::fs::create_dir_all(&temp_path).expect("create undeletable temp");
    std::fs::write(temp_path.join("payload"), b"keep").expect("write payload");
    insert_task_at_status(&db, "blocked", &save_dir, blocked, 4).await;
    db.update_task_progress("blocked", 4)
        .await
        .expect("own partial");
    for delete_files in [true, false] {
        let error = manager
            .delete_task("blocked", delete_files)
            .await
            .expect_err("directory occupying the owned temp path must keep the task");
        assert!(matches!(error, DeleteTaskError::Cleanup(_)), "{error}");
        assert!(db.load_task_by_id("blocked").await.expect("load").is_some());
    }
    assert_eq!(
        std::fs::read(temp_path.join("payload")).expect("payload preserved"),
        b"keep"
    );

    drop(manager);
    drop(db);
    if let Err(error) = std::fs::remove_dir_all(&dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        crate::logger::report_warning(
            "download-manager-test",
            "remove impossible-name fixture",
            &error,
        );
    }
}

#[tokio::test]
async fn record_only_delete_cleans_owned_partials_and_keeps_outputs() {
    let dir = unique_filetrack_test_dir("record_only_delete");
    std::fs::create_dir_all(&dir).expect("create fixture");
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect database");
    let mut manager = sched_manager(&db, 1);
    let save_dir = dir.to_string_lossy();
    manager.default_save_dir = save_dir.to_string();
    for (id, status) in [
        ("paused", 2),
        ("failed", 4),
        ("unowned", 4),
        ("completed", 3),
    ] {
        insert_task_at_status(&db, id, &save_dir, id, status).await;
    }
    insert_task_at_status(&db, "shared", &save_dir, "shared", 4).await;
    insert_task_at_status(&db, "named-output", &save_dir, "shared.fdownloading", 3).await;
    db.record_http_partial("shared", "shared.fdownloading")
        .await
        .expect("register shared partial");
    db.record_http_partial("paused", "paused.fdownloading")
        .await
        .expect("register paused partial");
    db.record_http_partial("failed", "failed.fdownloading")
        .await
        .expect("register failed partial");
    db.record_audio_output("paused", "paused.audio.m4a")
        .await
        .expect("register audio output");
    db.record_audio_partial("paused", "paused.audio.m4a.fdownloading")
        .await
        .expect("register audio partial");
    let remove = [
        "paused.fdownloading",
        "failed.fdownloading",
        "paused.audio.m4a.fdownloading",
    ];
    let keep = [
        "paused",
        "completed",
        "unowned.fdownloading",
        "shared.fdownloading",
        "paused.audio.m4a",
    ];
    for name in remove.into_iter().chain(keep) {
        std::fs::write(dir.join(name), name).expect("write fixture data");
    }
    #[cfg(feature = "bt")]
    for (id, status) in [("bt-paused", 2), ("bt-completed", 3)] {
        let stage = bt_downloader::bt_stage_dir(&save_dir, id).join("torrent");
        std::fs::create_dir_all(&stage).expect("create BT staging directory");
        let path = stage.join("data.bin");
        std::fs::write(&path, b"data").expect("write BT data");
        db.insert_task(
            id,
            "magnet:?xt=urn:btih:0000000000000000000000000000000000000001",
            "torrent",
            &save_dir,
            1,
            0,
            "",
            "",
            "",
            0,
        )
        .await
        .expect("insert BT task");
        db.update_task_status(id, status, "")
            .await
            .expect("set BT status");
        manager
            .delete_task(id, false)
            .await
            .expect("delete BT record");
        if status == 3 {
            assert_eq!(
                std::fs::read(&path).expect("preserved recovery data"),
                b"data"
            );
        } else {
            assert!(!path.exists(), "unfinished task staging must be cleaned");
        }
    }
    manager
        .delete_task("paused", false)
        .await
        .expect("delete paused record");
    let outcome = manager
        .delete_tasks_batch(
            &[
                "failed".into(),
                "unowned".into(),
                "completed".into(),
                "shared".into(),
                "named-output".into(),
            ],
            false,
        )
        .await
        .expect("batch delete records");
    assert_eq!((outcome.deleted, outcome.failed), (5, 0));
    for id in [
        "paused",
        "failed",
        "unowned",
        "completed",
        "shared",
        "named-output",
    ] {
        assert!(
            db.load_task_by_id(id).await.expect("load task").is_none(),
            "{id}"
        );
    }
    for name in remove {
        assert!(!dir.join(name).exists(), "{name}");
    }
    for name in keep {
        assert_eq!(
            std::fs::read(dir.join(name)).expect("retained data"),
            name.as_bytes()
        );
    }
    std::fs::remove_dir_all(dir).expect("clean fixture");
}

#[test]
fn file_in_use_is_told_apart_from_other_cleanup_failures() {
    let cleanup =
        |error: std::io::Error| DeleteTaskError::Cleanup(crate::error::DownloadError::Io(error));
    assert!(cleanup(std::io::ErrorKind::ResourceBusy.into()).is_file_in_use());
    assert!(cleanup(std::io::ErrorKind::ExecutableFileBusy.into()).is_file_in_use());
    assert!(!cleanup(std::io::ErrorKind::PermissionDenied.into()).is_file_in_use());
    // Windows 共享冲突 / 锁冲突：std 不归类，只认原始错误码。
    assert_eq!(
        cleanup(std::io::Error::from_raw_os_error(32)).is_file_in_use(),
        cfg!(windows)
    );
    assert_eq!(
        cleanup(std::io::Error::from_raw_os_error(33)).is_file_in_use(),
        cfg!(windows)
    );
    // 记录读写失败不是文件占用。
    assert!(
        !DeleteTaskError::Record(crate::error::DownloadError::Io(
            std::io::ErrorKind::ResourceBusy.into()
        ))
        .is_file_in_use()
    );
}

/// 删除队列后，迁回主队列的排队任务按主队列容量立即重新调度。
#[tokio::test]
async fn deleting_queue_reschedules_migrated_pending_task() {
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect mem db");
    db.seed_builtin_queues().await.expect("seed");
    db.insert_queue("work", "Work", 0, 0, 1, "", 2, 0, "")
        .await
        .expect("insert queue");
    insert_paused_task_in_queue(&db, "p1", "work").await;
    let mut mgr = sched_manager(&db, 8);
    mgr.load_queues().await;
    occupy_slot(&mut mgr, "occupier", 1, "work", false);
    mgr.resume_task("p1").await;
    assert_eq!(mgr.queue.pending.len(), 1);

    mgr.delete_queue("work".into()).await;
    assert!(
        mgr.queue.pending.is_empty(),
        "迁回无限制的主队列后应立即起跑"
    );
    assert!(mgr.runs.is_active("p1"));
    cancel_all_active(&mgr);
}

/// 删除队列时 DB 重归属任务，事件流必须把受影响的任务定向迁回主队列。
#[tokio::test]
async fn delete_queue_emits_task_migrations_before_queue_list() {
    let db = Db::connect("sqlite::memory:")
        .await
        .expect("connect mem db");
    db.seed_builtin_queues().await.expect("seed");
    db.insert_queue("work", "Work", 0, 0, 0, "", 2, 0, "")
        .await
        .expect("insert queue");
    for id in ["a", "b"] {
        db.insert_task(
            id,
            "http://example.com/file",
            "file",
            "/tmp",
            0,
            0,
            "",
            "work",
            "",
            0,
        )
        .await
        .expect("insert task");
    }
    let sink = Arc::new(RecordingSink::new());
    let mut mgr = DownloadManager::new(
        db.clone(),
        DownloadManagerConfig {
            max_concurrent: 1,
            speed_limit_bps: 0,
            upload_limit_bps: 0,
            default_save_dir: "/tmp".to_owned(),
            app_data_dir: String::new(),
            data_dir: std::env::temp_dir(),
            bt_config: BtConfig::default(),
            proxy_config: ProxyConfig::default(),
            user_agent: String::new(),
        },
        sink.clone(),
        Arc::new(crate::NoopSelection),
    )
    .expect("construct manager");

    mgr.delete_queue("work".to_owned()).await;
    let events = sink.events();
    let mut moved: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            EngineEvent::TaskQueueChanged { task_id, queue_id } if queue_id == MAIN_QUEUE_ID => {
                Some(task_id.as_str())
            }
            _ => None,
        })
        .collect();
    moved.sort_unstable();
    assert_eq!(moved, ["a", "b"]);
    let migration_end = events
        .iter()
        .rposition(|event| matches!(event, EngineEvent::TaskQueueChanged { .. }))
        .expect("migration event");
    // 队列顺序无变化（此处队列始终为空）时不再发布位置事件；其余事件的相对顺序不变。
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::QueuePositionsChanged(_)))
    );
    let snapshot_index = events
        .iter()
        .position(|event| matches!(event, EngineEvent::TasksSnapshot(_)))
        .expect("task snapshot");
    let queues_index = events
        .iter()
        .position(|event| matches!(event, EngineEvent::QueuesChanged(_)))
        .expect("queue list");
    assert!(migration_end < snapshot_index && snapshot_index < queues_index);
    let EngineEvent::TasksSnapshot(tasks) = &events[snapshot_index] else {
        panic!("task snapshot missing")
    };
    for id in ["a", "b"] {
        let task = tasks
            .iter()
            .find(|task| task.task_id == id)
            .expect("migrated task");
        assert_eq!(task.queue_id, MAIN_QUEUE_ID);
        assert_eq!(task.queue_order, 0, "snapshot must carry DB-reset order");
    }
    for id in ["a", "b"] {
        assert_eq!(
            db.load_task_by_id(id)
                .await
                .expect("load")
                .expect("task")
                .queue_id,
            MAIN_QUEUE_ID,
        );
    }
}
