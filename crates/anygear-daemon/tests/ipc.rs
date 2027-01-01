//! End-to-end tests: a real service on a throwaway endpoint, real clients, fake devices.

use std::sync::Arc;

use anygear_core::{
    CapabilityState, CapabilityValue, ControlsState, DeviceControls, InterfaceInfo, MockControls,
    MockDiscovery, PhysicalDevice,
};
use anygear_daemon::{bind, Context, ServeError};
use anygear_ipc::{
    Client, ClientError, Endpoint, ServiceStatus, DEVICE_ERROR, DEVICE_NOT_FOUND,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_NOT_FOUND,
    METHOD_SERVICE_SHUTDOWN, METHOD_SERVICE_STATUS, PARSE_ERROR,
};
use serde_json::{json, Value};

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
    let none = MockControls {
        controls: None,
        set_result: Err("unsupported".into()),
    };
    start_with(test, interfaces, none).await
}

async fn start_with(
    test: &str,
    interfaces: Vec<InterfaceInfo>,
    controls: MockControls,
) -> Endpoint {
    let endpoint = Endpoint::for_test(&format!("{test}-{}", std::process::id()));
    let server = bind(&endpoint).await.expect("bind test endpoint");
    let ctx = Context::new(Arc::new(MockDiscovery(interfaces)), Arc::new(controls));
    tokio::spawn(server.run(ctx));
    endpoint
}

fn superlight_controls(state: ControlsState) -> DeviceControls {
    DeviceControls {
        name: "Logitech G Pro X Superlight".into(),
        definition: "logitech-g-pro-x-superlight".into(),
        kind: "mouse".into(),
        experimental: true,
        untested: false,
        through_receiver: true,
        asleep: false,
        pending: vec![],
        evidence: None,
        notice: None,
        state,
    }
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

#[tokio::test]
async fn returns_device_controls() {
    let ready = superlight_controls(ControlsState::Ready {
        capabilities: vec![CapabilityState::Battery {
            percent: Some(80),
            charging: false,
        }],
    });
    let controls = MockControls {
        controls: Some(ready.clone()),
        set_result: Ok(ready.clone()),
    };
    let endpoint = start_with("controls", two_products(), controls).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let got: Option<DeviceControls> = client
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({"vendor_id": 0x046d, "product_id": 0xc547}),
        )
        .await
        .unwrap();
    assert_eq!(got, Some(ready));
}

#[tokio::test]
async fn asleep_device_is_reported_as_state_not_error() {
    let asleep = superlight_controls(ControlsState::NotResponding);
    let controls = MockControls {
        controls: Some(asleep.clone()),
        set_result: Ok(asleep),
    };
    let endpoint = start_with("asleep", two_products(), controls).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let got: Option<DeviceControls> = client
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({"vendor_id": 0x046d, "product_id": 0xc547}),
        )
        .await
        .unwrap();
    assert_eq!(got.unwrap().state, ControlsState::NotResponding);
}

#[tokio::test]
async fn unsupported_device_has_no_controls() {
    let endpoint = start("no_controls", two_products()).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let got: Option<DeviceControls> = client
        .call(
            METHOD_DEVICE_CONTROLS,
            json!({"vendor_id": 0x046d, "product_id": 0xc24f}),
        )
        .await
        .unwrap();
    assert_eq!(got, None);
}

#[tokio::test]
async fn unknown_device_is_not_found() {
    let endpoint = start("not_found", two_products()).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let error = client
        .call::<Value>(
            METHOD_DEVICE_CONTROLS,
            json!({"vendor_id": 1, "product_id": 2}),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, ClientError::Rpc { code, .. } if code == DEVICE_NOT_FOUND));
}

#[tokio::test]
async fn set_reports_device_errors_in_plain_words() {
    let controls = MockControls {
        controls: None,
        set_result: Err("Onboard memory is on.".into()),
    };
    let endpoint = start_with("set_error", two_products(), controls).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let value = serde_json::to_value(CapabilityValue::Dpi(800)).unwrap();
    let error = client
        .call::<Value>(
            METHOD_DEVICE_SET,
            json!({"vendor_id": 0x046d, "product_id": 0xc547, "value": value}),
        )
        .await
        .unwrap_err();
    match error {
        ClientError::Rpc { code, message } => {
            assert_eq!(code, DEVICE_ERROR);
            assert_eq!(message, "Onboard memory is on.");
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn capability_values_have_a_stable_wire_format() {
    assert_eq!(
        serde_json::to_value(CapabilityValue::Dpi(800)).unwrap(),
        json!({"kind": "dpi", "value": 800})
    );
    assert_eq!(
        serde_json::to_value(CapabilityValue::OnboardMemory(false)).unwrap(),
        json!({"kind": "onboard_memory", "value": false})
    );
}

#[tokio::test]
async fn shutdown_replies_then_calls_the_shutdown_hook() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let called = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&called);
    let endpoint = Endpoint::for_test(&format!("shutdown-{}", std::process::id()));
    let server = bind(&endpoint).await.unwrap();
    let ctx = Context::full(
        Arc::new(MockDiscovery(vec![])),
        Arc::new(MockControls {
            controls: None,
            set_result: Err("x".into()),
        }),
        Arc::new(anygear_core::audio::MockAudio(std::sync::Mutex::new(
            vec![],
        ))),
        Some(Arc::new(move || flag.store(true, Ordering::SeqCst))),
    );
    tokio::spawn(server.run(ctx));
    let mut client = Client::connect(&endpoint).await.unwrap();
    let ok: bool = client
        .call(METHOD_SERVICE_SHUTDOWN, Value::Null)
        .await
        .unwrap();
    assert!(ok);
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert!(called.load(Ordering::SeqCst));
}

#[tokio::test]
async fn audio_list_and_set() {
    use anygear_core::audio::{AudioDevice, AudioValue, Direction, MockAudio};
    let iem = AudioDevice {
        id: "iem".into(),
        name: "IEMs (KM-HIFI-384KHZ)".into(),
        direction: Direction::Output,
        form_factor: Some("headphones".into()),
        is_default: true,
        volume: 9,
        muted: false,
        balance: Some(0),
        format: None,
        active: false,
        container: None,
    };
    let endpoint = Endpoint::for_test(&format!("audio-{}", std::process::id()));
    let server = bind(&endpoint).await.unwrap();
    let ctx = Context::full(
        Arc::new(MockDiscovery(vec![])),
        Arc::new(MockControls {
            controls: None,
            set_result: Err("x".into()),
        }),
        Arc::new(MockAudio(std::sync::Mutex::new(vec![iem]))),
        None,
    );
    tokio::spawn(server.run(ctx));
    let mut client = Client::connect(&endpoint).await.unwrap();
    let list: Vec<AudioDevice> = client.call("audio.list", Value::Null).await.unwrap();
    assert_eq!(list[0].volume, 9);
    let value = serde_json::to_value(AudioValue::Volume(20)).unwrap();
    let after: Vec<AudioDevice> = client
        .call("audio.set", json!({"id": "iem", "value": value}))
        .await
        .unwrap();
    assert_eq!(after[0].volume, 20);
    let gone = client
        .call::<Value>("audio.set", json!({"id": "nope", "value": value}))
        .await
        .unwrap_err();
    assert!(matches!(gone, ClientError::Rpc { code, .. } if code == DEVICE_ERROR));

    // A system without an equaliser says so when asked, and refuses a change.
    let eq: Value = client
        .call("audio.equalizer", json!({"id": "iem"}))
        .await
        .unwrap();
    assert_eq!(eq["missing"], "unsupported");
    assert_eq!(eq["bands"].as_array().unwrap().len(), 10);
    let refused = client
        .call::<Value>(
            "audio.equalizer",
            json!({"id": "iem", "setting": {"on": true, "gains": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]}}),
        )
        .await
        .unwrap_err();
    assert!(matches!(refused, ClientError::Rpc { code, .. } if code == DEVICE_ERROR));
}

#[tokio::test]
async fn profiles_save_apply_export_and_import() {
    let mouse = superlight_controls(ControlsState::Ready {
        capabilities: vec![CapabilityState::Dpi {
            value: 800,
            choices: vec![400, 800, 1600],
            changeable: true,
        }],
    });
    let controls = MockControls {
        controls: Some(mouse.clone()),
        set_result: Ok(mouse),
    };
    let endpoint = start_with("profiles", two_products(), controls).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let receiver = json!({"vendor_id": 0x046d, "product_id": 0xc547});
    let with = |extra: Value| {
        let mut v = receiver.clone();
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    };

    let list: Value = client
        .call("profiles.save", with(json!({"name": " Work "})))
        .await
        .unwrap();
    assert_eq!(list["profiles"][0]["name"], "Work");
    assert_eq!(list["active"], "Work");
    assert_eq!(list["changed"], false);

    let exported: Value = client
        .call("profiles.export", with(json!({"name": "Work"})))
        .await
        .unwrap();
    assert_eq!(exported["device"], "046d:c547");
    assert_eq!(exported["values"], json!([{"kind": "dpi", "value": 800}]));

    // A profile for another device is refused.
    let mut wheel = exported.clone();
    wheel["device"] = json!("046d:c24f");
    let err = client
        .call::<Value>("profiles.import", with(json!({"profile": wheel})))
        .await
        .unwrap_err();
    match err {
        ClientError::Rpc { code, message } => {
            assert_eq!(code, DEVICE_ERROR);
            assert!(message.contains("different device"), "{message}");
        }
        other => panic!("expected a device error, got {other:?}"),
    }

    // The same profile again gets a free name and doesn't become active.
    let list: Value = client
        .call("profiles.import", with(json!({"profile": exported})))
        .await
        .unwrap();
    assert_eq!(list["profiles"][1]["name"], "Work (2)");
    assert_eq!(list["active"], "Work");

    // Already matching: applying changes nothing and keeps it active.
    let applied: Value = client
        .call("profiles.apply", with(json!({"name": "Work (2)"})))
        .await
        .unwrap();
    assert_eq!(applied["profiles"]["active"], "Work (2)");
    assert_eq!(applied["controls"]["name"], "Logitech G Pro X Superlight");

    // Any other change marks the active profile as changed.
    let _: Value = client
        .call(
            METHOD_DEVICE_SET,
            with(json!({"value": {"kind": "dpi", "value": 1600}})),
        )
        .await
        .unwrap();
    let list: Value = client
        .call("profiles.list", receiver.clone())
        .await
        .unwrap();
    assert_eq!(list["changed"], true);

    let list: Value = client
        .call("profiles.delete", with(json!({"name": "Work"})))
        .await
        .unwrap();
    assert_eq!(list["profiles"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn lights_are_refused_by_a_device_without_them() {
    let endpoint = start("lights", two_products()).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    let error = client
        .call::<Value>(
            "device.lights",
            json!({"vendor_id": 0x046d, "product_id": 0xc24f, "count": 3}),
        )
        .await
        .unwrap_err();
    match error {
        ClientError::Rpc { code, message } => {
            assert_eq!(code, DEVICE_ERROR);
            assert_eq!(message, "This device has no lights AnyGear can test.");
        }
        other => panic!("unexpected {other:?}"),
    }
    let error = client
        .call::<Value>(
            "device.lights",
            json!({"vendor_id": 0x046d, "product_id": 0xc24f}),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, ClientError::Rpc { code, .. } if code == anygear_ipc::INVALID_PARAMS),
        "count is needed"
    );
}

#[tokio::test]
async fn a_linked_app_switches_the_profile_when_it_comes_to_the_front() {
    let mouse = superlight_controls(ControlsState::Ready {
        capabilities: vec![CapabilityState::Dpi {
            value: 800,
            choices: vec![400, 800, 1600],
            changeable: true,
        }],
    });
    let controls = MockControls {
        controls: Some(mouse.clone()),
        set_result: Ok(mouse),
    };
    let ctx = Context::new(Arc::new(MockDiscovery(two_products())), Arc::new(controls));
    let call = |method: &str, params: Value| {
        let line =
            json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
        let ctx = Arc::clone(&ctx);
        async move {
            let response =
                serde_json::to_value(anygear_daemon::handle_line(&line, &ctx).await).unwrap();
            assert!(response.get("error").is_none(), "{response}");
            response["result"].clone()
        }
    };
    let receiver = |extra: Value| {
        let mut v = json!({"vendor_id": 0x046d, "product_id": 0xc547});
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    };
    call("profiles.save", receiver(json!({"name": "Gaming"}))).await;
    call("profiles.save", receiver(json!({"name": "Desktop"}))).await;
    let list = call(
        "profiles.link_app",
        receiver(json!({"name": "Gaming", "app": r"C:\Games\Game.exe"})),
    )
    .await;
    assert_eq!(
        list["apps"],
        json!([{"app": "game.exe", "profile": "Gaming"}])
    );
    let list = call(
        "profiles.set_fallback",
        receiver(json!({"name": "Desktop"})),
    )
    .await;
    assert_eq!(list["fallback"], "Desktop");
    assert_eq!(list["active"], "Desktop");

    let switched = ctx.app_in_front(r"D:\Games\GAME.EXE");
    assert_eq!(switched.len(), 1, "{switched:?}");
    assert_eq!(switched[0].profile, "Gaming");
    assert_eq!(switched[0].error, None);
    assert!(
        ctx.app_in_front("game.exe").is_empty(),
        "same app, nothing to do"
    );
    // Opening AnyGear itself keeps the game's profile, so it can be edited.
    assert!(ctx.app_in_front("AnyGear.exe").is_empty());
    let list = call("profiles.list", receiver(json!({}))).await;
    assert_eq!(list["active"], "Gaming");

    // Unsaved changes are never thrown away by a switch.
    call(
        METHOD_DEVICE_SET,
        receiver(json!({"value": {"kind": "dpi", "value": 1600}})),
    )
    .await;
    assert!(ctx.app_in_front("explorer.exe").is_empty());

    call("profiles.save", receiver(json!({"name": "Gaming"}))).await;
    let switched = ctx.app_in_front("firefox");
    assert_eq!(switched[0].profile, "Desktop");

    let apps = call("apps.recent", Value::Null).await;
    assert_eq!(apps["current"], "firefox");
    assert_eq!(
        apps["recent"],
        json!(["firefox", "explorer.exe", "game.exe"])
    );

    let list = call("profiles.unlink_app", receiver(json!({"app": "Game.exe"}))).await;
    assert_eq!(list["apps"], json!([]));
}

#[tokio::test]
async fn macros_are_saved_listed_and_bind_their_trigger_keys() {
    let ctx = Context::new(
        Arc::new(MockDiscovery(vec![])),
        Arc::new(MockControls {
            controls: None,
            set_result: Err("unsupported".into()),
        }),
    );
    let call = |method: &str, params: Value| {
        let line =
            json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
        let ctx = Arc::clone(&ctx);
        async move { serde_json::to_value(anygear_daemon::handle_line(&line, &ctx).await).unwrap() }
    };
    let m = json!({"name": " Reload ", "trigger": 0x69, "steps": [
        {"kind": "key_down", "key": 0x15}, {"kind": "wait", "ms": 30}, {"kind": "key_up", "key": 0x15}
    ]});
    let r = call("macros.save", json!({"macro": m})).await;
    assert_eq!(r["result"]["macros"][0]["name"], "Reload", "{r}");
    assert_eq!(r["result"]["macros"][0]["repeat"], "once");
    assert_eq!(ctx.bound.load(std::sync::atomic::Ordering::Relaxed), 0b10);

    let bad = json!({"name": "Bad", "steps": [{"kind": "key_down", "key": 0x68}]});
    let r = call("macros.save", json!({"macro": bad})).await;
    assert_eq!(r["error"]["code"], DEVICE_ERROR, "{r}");

    let r = call("macros.list", Value::Null).await;
    assert_eq!(r["result"]["macros"].as_array().unwrap().len(), 1);
    let r = call("macros.delete", json!({"name": "Reload"})).await;
    assert_eq!(r["result"]["macros"], json!([]));
    assert_eq!(ctx.bound.load(std::sync::atomic::Ordering::Relaxed), 0);
}

/// Both reach the device code through the service, which refuses them for this device itself.
#[tokio::test]
async fn one_off_actions_are_refused_by_other_devices_and_must_make_sense() {
    let endpoint = start("actions", two_products()).await;
    let mut client = Client::connect(&endpoint).await.unwrap();
    for (method, extra, expected) in [
        (
            "device.wheel_action",
            json!({"action": "center"}),
            DEVICE_ERROR,
        ),
        (
            "device.wheel_action",
            json!({"action": "update"}),
            anygear_ipc::INVALID_PARAMS,
        ),
        ("device.screen", json!({"picture": [0]}), DEVICE_ERROR),
    ] {
        let mut params = json!({"vendor_id": 0x046d, "product_id": 0xc24f});
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let error = client.call::<Value>(method, params).await.unwrap_err();
        assert!(
            matches!(&error, ClientError::Rpc { code, .. } if *code == expected),
            "{method}: {error:?}"
        );
    }
}
