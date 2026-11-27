//! End-to-end tests: a real service on a throwaway endpoint, real clients, fake devices.

use std::sync::Arc;

use anygear_core::{InterfaceInfo, MockDiscovery, PhysicalDevice};
use anygear_daemon::{bind, ServeError};
use anygear_ipc::{
    Client, ClientError, Endpoint, ServiceStatus, METHOD_DEVICES_LIST, METHOD_NOT_FOUND,
    METHOD_SERVICE_STATUS, PARSE_ERROR,
};
use serde_json::Value;

fn interface(pid: u16, number: i32, product: &str) -> InterfaceInfo {
    InterfaceInfo {
        vendor_id: 0x046d,
        product_id: pid,
        manufacturer: Some("Logitech".to_string()),
        product: Some(product.to_string()),
        usage_page: 0xff00,
        usage: 1,
        interface_number: number,
        path: format!("mock-{pid:04x}-{number}"),
    }
}

fn two_products() -> Vec<InterfaceInfo> {
    vec![
        interface(0xc547, 0, "USB Receiver"),
        interface(0xc547, 1, "USB Receiver"),
        interface(0xc24f, 0, "G29 Driving Force Racing Wheel"),
    ]
}

/// Starts a service for one test and returns its endpoint.
async fn start(test: &str, interfaces: Vec<InterfaceInfo>) -> Endpoint {
    let endpoint = Endpoint::for_test(&format!("{test}-{}", std::process::id()));
    let server = bind(&endpoint).await.expect("bind test endpoint");
    tokio::spawn(server.run(Arc::new(MockDiscovery(interfaces))));
    endpoint
}

#[tokio::test]
async fn lists_devices() {
    let endpoint = start("lists_devices", two_products()).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let devices: Vec<PhysicalDevice> = client.call(METHOD_DEVICES_LIST, Value::Null).await.unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].display_name(), "G29 Driving Force Racing Wheel");
    assert_eq!(devices[1].display_name(), "USB Receiver");
    assert_eq!(devices[1].interfaces.len(), 2);
}

#[tokio::test]
async fn reports_status() {
    let endpoint = start("reports_status", vec![]).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let status: ServiceStatus = client
        .call(METHOD_SERVICE_STATUS, Value::Null)
        .await
        .unwrap();
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn unknown_method_keeps_connection() {
    let endpoint = start("unknown_method", vec![]).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let error = client.call::<Value>("nope", Value::Null).await.unwrap_err();
    assert!(matches!(error, ClientError::Rpc { code, .. } if code == METHOD_NOT_FOUND));
    let status: ServiceStatus = client
        .call(METHOD_SERVICE_STATUS, Value::Null)
        .await
        .unwrap();
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn malformed_json_keeps_connection() {
    let endpoint = start("malformed_json", vec![]).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let response = client.send_raw_line("{not json").await.unwrap();
    assert_eq!(response.error.unwrap().code, PARSE_ERROR);
    assert_eq!(response.id, None);
    let status: ServiceStatus = client
        .call(METHOD_SERVICE_STATUS, Value::Null)
        .await
        .unwrap();
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn request_without_method_is_rejected_with_its_id() {
    let endpoint = start("no_method", vec![]).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let response = client
        .send_raw_line(r#"{"jsonrpc":"2.0","id":9}"#)
        .await
        .unwrap();
    assert_eq!(response.id, Some(9));
    assert_eq!(response.error.unwrap().code, anygear_ipc::INVALID_REQUEST);
}

#[tokio::test]
async fn two_clients_at_once() {
    let endpoint = start("two_clients", two_products()).await;
    let mut first = Client::connect(&endpoint).await.unwrap();
    let mut second = Client::connect(&endpoint).await.unwrap();
    let (a, b) = tokio::join!(
        first.call::<Vec<PhysicalDevice>>(METHOD_DEVICES_LIST, Value::Null),
        second.call::<Vec<PhysicalDevice>>(METHOD_DEVICES_LIST, Value::Null),
    );
    assert_eq!(a.unwrap().len(), 2);
    assert_eq!(b.unwrap().len(), 2);
}

#[tokio::test]
async fn second_server_is_rejected() {
    let endpoint = start("second_server", two_products()).await;
    let second = bind(&endpoint).await;
    assert!(matches!(second, Err(ServeError::AlreadyRunning)));
    // The first service is untouched.
    let mut client = Client::connect(&endpoint).await.unwrap();
    let devices: Vec<PhysicalDevice> = client.call(METHOD_DEVICES_LIST, Value::Null).await.unwrap();
    assert_eq!(devices.len(), 2);
}

#[tokio::test]
async fn empty_device_list() {
    let endpoint = start("empty_list", vec![]).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let devices: Vec<PhysicalDevice> = client.call(METHOD_DEVICES_LIST, Value::Null).await.unwrap();
    assert!(devices.is_empty());
}
