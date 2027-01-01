use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{
    AbortIncompleteMultipartUpload, BucketLifecycleConfiguration, ExpirationStatus, LifecycleRule,
    LifecycleRuleFilter,
};
use serial_test::serial;
use uuid::Uuid;

use super::support::LiveApp;

#[tokio::test]
#[ignore = "requires isolated loopback RustFS with a private bucket"]
#[serial]
async fn lifecycle_aborts_only_incomplete_multipart() {
    let app = LiveApp::spawn(None).await;
    let endpoint = app.config.s3.endpoint.clone().expect("S3 endpoint");
    let anonymous = app
        .client
        .get(format!("{endpoint}/{}?list-type=2", app.config.s3.bucket))
        .send()
        .await
        .expect("anonymous bucket list");
    assert!(
        anonymous.status() == reqwest::StatusCode::FORBIDDEN
            || anonymous.status() == reqwest::StatusCode::UNAUTHORIZED
    );

    let prefix = format!("stage6-lifecycle-{}/", Uuid::new_v4().simple());
    let keep_key = format!("{prefix}keep.zip");
    let keep_bytes = b"completed object must survive".to_vec();
    app.s3
        .put_object()
        .bucket(&app.config.s3.bucket)
        .key(&keep_key)
        .body(ByteStream::from(keep_bytes.clone()))
        .send()
        .await
        .expect("put completed control object");

    let orphan_key = format!("{prefix}orphan.zip");
    let created = app
        .s3
        .create_multipart_upload()
        .bucket(&app.config.s3.bucket)
        .key(&orphan_key)
        .send()
        .await
        .expect("create incomplete multipart");
    let upload_id = created.upload_id().expect("upload ID").to_string();
    app.s3
        .upload_part()
        .bucket(&app.config.s3.bucket)
        .key(&orphan_key)
        .upload_id(&upload_id)
        .part_number(1)
        .body(ByteStream::from(vec![9_u8; 1024]))
        .send()
        .await
        .expect("upload incomplete part");
    assert_eq!(app.multipart_uploads(&prefix).await.len(), 1);

    // The disposable container maps one lifecycle day to two seconds. This
    // exercises the real age-based rule; an exact 86400-second wait is not claimed.
    let rule = LifecycleRule::builder()
        .id("stage6-abort-incomplete-only")
        .filter(
            LifecycleRuleFilter::builder()
                .prefix(prefix.clone())
                .build(),
        )
        .status(ExpirationStatus::Enabled)
        .abort_incomplete_multipart_upload(
            AbortIncompleteMultipartUpload::builder()
                .days_after_initiation(1)
                .build(),
        )
        .build()
        .expect("lifecycle rule");
    let configuration = BucketLifecycleConfiguration::builder()
        .rules(rule)
        .build()
        .expect("lifecycle configuration");
    app.s3
        .put_bucket_lifecycle_configuration()
        .bucket(&app.config.s3.bucket)
        .lifecycle_configuration(configuration)
        .send()
        .await
        .expect("put isolated lifecycle configuration");

    let stored = app
        .s3
        .get_bucket_lifecycle_configuration()
        .bucket(&app.config.s3.bucket)
        .send()
        .await
        .expect("get isolated lifecycle configuration");
    assert_eq!(stored.rules().len(), 1);
    let stored_rule = &stored.rules()[0];
    assert!(stored_rule.expiration().is_none());
    assert_eq!(
        stored_rule
            .abort_incomplete_multipart_upload()
            .and_then(|rule| rule.days_after_initiation()),
        Some(1)
    );

    let mut aborted = false;
    for _ in 0..60 {
        if app.multipart_uploads(&prefix).await.is_empty() {
            aborted = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert!(aborted, "scanner did not abort incomplete multipart upload");
    assert_eq!(app.object_bytes(&keep_key).await, keep_bytes);
    assert_eq!(app.object_keys(&prefix).await, vec![keep_key]);
    assert!(app.multipart_uploads(&prefix).await.is_empty());
}
