use super::*;

fn client() -> (CdpClient, mpsc::UnboundedReceiver<String>) {
    let (outbound_tx, rx) = mpsc::unbounded_channel();
    let client = CdpClient {
        next_id: Arc::new(AtomicU64::new(1)),
        outbound_tx,
        pending: PendingMap::default(),
        events: Arc::new(Mutex::new(CdpEventLog::default())),
        session_id: String::new(),
        target_id: String::new(),
        reader_task: tokio::spawn(async {}),
        writer_task: tokio::spawn(async {}),
    };
    (client, rx)
}

#[tokio::test]
async fn pending_ends_with_its_request() {
    let (client, mut rx) = client();
    let send = || client.send_page("sample", Value::Null, Duration::from_secs(1));
    let mut retained = Box::pin(send());
    assert!(futures_util::poll!(&mut retained).is_pending());
    assert!(rx.try_recv().is_ok());
    let mut canceled = Box::pin(send());
    assert!(futures_util::poll!(&mut canceled).is_pending());
    assert!(rx.try_recv().is_ok());
    drop(canceled);
    assert_eq!(client.pending.lock().unwrap().len(), 1);
    let reply = client.pending.lock().unwrap().remove(&1).unwrap();
    reply.send(Ok(json!(7))).unwrap();
    assert_eq!(retained.await.unwrap(), json!(7));
}

#[tokio::test]
async fn closed_queue_keeps_no_pending_request() {
    let (client, rx) = client();
    drop(rx);
    let result = client
        .send_page("sample", Value::Null, Duration::from_secs(1))
        .await;
    assert!(result.is_err());
    assert!(client.pending.lock().unwrap().is_empty());
}
