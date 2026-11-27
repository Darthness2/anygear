# Milestone 0: Skeleton Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust workspace where the background service `anygeard` runs and `anygear list` shows connected HID devices through it, building and passing tests on Windows, Linux and macOS in CI.

**Architecture:** Four crates in one Cargo workspace. `anygear-core` enumerates HID devices behind a `Discovery` trait. `anygear-ipc` defines JSON-RPC 2.0 messages, the per-user endpoint and an async client. `anygear-daemon` serves the API over a named pipe (Windows) or Unix socket (Linux, macOS). `anygear-cli` is a client that starts the service if it is not running.

**Tech Stack:** Rust stable, `hidapi`, `tokio`, `interprocess` (tokio local sockets), `serde`/`serde_json`, `clap`, `thiserror`, `anyhow`. Use the latest released version of each (`cargo add`), and check its current docs for the exact API before writing against it.

**Spec:** `docs/superpowers/specs/2026-11-27-anygear-design.md` (sections 5.1 to 5.4, 12, 13)

## Global Constraints

- Licence: GPL-3.0-or-later. Every crate's `Cargo.toml` has `license = "GPL-3.0-or-later"`.
- Crate names exactly: `anygear-core`, `anygear-ipc`, `anygear-daemon` (binary `anygeard`), `anygear-cli` (binary `anygear`).
- IPC is JSON-RPC 2.0, one JSON message per line, over a named pipe on Windows and a Unix domain socket on Linux and macOS, reachable only by the current user.
- The service runs per user and must not need administrator rights.
- Clients never open a device themselves; only the service touches hardware.
- Serial numbers are never read into any type that crosses IPC.
- Milestone 0 only enumerates devices. Nothing is opened and nothing is written to a device.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` must pass on all three OSes.

## Review Focus

Each line is pinned by a test in the task named.

1. A client sends a line that is not valid JSON: the service replies with error `-32700` and keeps the connection open (Task 4).
2. A client calls a method that does not exist: error `-32601`, connection stays open (Task 4).
3. A device reports no product or manufacturer string: it is listed as `Unknown device`, not dropped and not a crash (Task 2, Task 5).
4. A second `anygeard` is started while one is running: it exits with code 2 and a one-line message, leaving the first untouched (Task 4).
5. `anygear list` runs when no service is running and `anygeard` cannot be found: it exits with code 1 and says the service could not be started, without hanging (Task 5).

---

## File Structure

```
Cargo.toml                         workspace manifest, shared dependency versions
rust-toolchain.toml                pins the stable channel, rustfmt and clippy
.gitignore
LICENSE                            GPL-3.0 text
README.md                          what AnyGear is, how to build and run
.github/workflows/ci.yml           fmt, clippy, test on three OSes
crates/anygear-core/src/lib.rs     re-exports
crates/anygear-core/src/device.rs  InterfaceInfo, PhysicalDevice, group_devices
crates/anygear-core/src/discovery.rs  Discovery trait, HidDiscovery, MockDiscovery
crates/anygear-ipc/src/lib.rs      re-exports
crates/anygear-ipc/src/protocol.rs Request, Response, RpcError, error codes, method names, ServiceStatus
crates/anygear-ipc/src/endpoint.rs Endpoint and where it lives per OS
crates/anygear-ipc/src/client.rs   Client
crates/anygear-daemon/src/lib.rs   serve()
crates/anygear-daemon/src/handlers.rs  method dispatch
crates/anygear-daemon/src/main.rs  binary entry, single-instance check
crates/anygear-daemon/tests/ipc.rs integration tests
crates/anygear-cli/src/main.rs     argument parsing, exit codes
crates/anygear-cli/src/connect.rs  connect, starting the service if needed
crates/anygear-cli/src/render.rs   table and JSON output
```

---

### Task 1: Workspace, licence and CI

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.gitignore`, `LICENSE`, `.github/workflows/ci.yml`
- Create: `crates/anygear-core/{Cargo.toml,src/lib.rs}`, `crates/anygear-ipc/{Cargo.toml,src/lib.rs}`, `crates/anygear-daemon/{Cargo.toml,src/lib.rs,src/main.rs}`, `crates/anygear-cli/{Cargo.toml,src/main.rs}`
- Modify: `README.md`

**Interfaces:**
- Produces: a workspace with `resolver = "2"`, `[workspace.package]` holding `version = "0.1.0"`, `edition = "2021"`, `license = "GPL-3.0-or-later"`, `repository = "https://github.com/Darthness2/anygear"`, and `[workspace.dependencies]` for every third-party crate so member crates use `{ workspace = true }`.

- [ ] **Step 1:** Create the workspace manifest, `rust-toolchain.toml` (`channel = "stable"`, components `rustfmt`, `clippy`) and `.gitignore` (`/target`, editor folders).
- [ ] **Step 2:** Create the four crates with empty library or `fn main() {}` bodies and the binary names from Global Constraints.
- [ ] **Step 3:** Add `LICENSE` with the unmodified GPL-3.0 text from `https://www.gnu.org/licenses/gpl-3.0.txt`.
- [ ] **Step 4:** Write `.github/workflows/ci.yml`: on push and pull request; matrix `ubuntu-latest`, `windows-latest`, `macos-latest`; on Ubuntu install `libudev-dev` first; then `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- [ ] **Step 5:** Replace `README.md` with: one paragraph on what AnyGear is, a status line ("early development, milestone 0"), build instructions (`cargo build --workspace`), and the licence.
- [ ] **Step 6:** Run `cargo build --workspace`. Expected: finishes with no errors and no warnings.
- [ ] **Step 7:** Commit: `chore: workspace skeleton, licence and CI`.

---

### Task 2: Device model and discovery (`anygear-core`)

**Files:**
- Create: `crates/anygear-core/src/device.rs`, `crates/anygear-core/src/discovery.rs`
- Modify: `crates/anygear-core/src/lib.rs`, `crates/anygear-core/Cargo.toml`
- Test: unit tests in `device.rs` and `discovery.rs`

**Interfaces:**
- Produces:

```rust
// device.rs — all derive Debug, Clone, PartialEq, Eq, Serialize, Deserialize
pub struct InterfaceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub path: String,
}
pub struct PhysicalDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub interfaces: Vec<DeviceInterface>,
}
pub struct DeviceInterface { pub usage_page: u16, pub usage: u16, pub interface_number: i32, pub path: String }
pub fn group_devices(interfaces: &[InterfaceInfo]) -> Vec<PhysicalDevice>;
impl PhysicalDevice { pub fn display_name(&self) -> String; }

// discovery.rs
pub trait Discovery: Send + Sync { fn enumerate(&self) -> Result<Vec<InterfaceInfo>, DiscoveryError>; }
pub struct HidDiscovery;            // real, uses hidapi; creates a fresh HidApi per call
pub struct MockDiscovery(pub Vec<InterfaceInfo>);
#[derive(thiserror::Error, Debug)] pub enum DiscoveryError { #[error("HID backend error: {0}")] Backend(String) }
```

Rules the tests pin:
- `group_devices` groups by `(vendor_id, product_id)`. The group's `manufacturer` and `product` are the first non-empty value among its interfaces; empty or whitespace-only strings count as missing.
- Output is sorted by `(vendor_id, product_id)`; each group's interfaces are sorted by `(interface_number, usage_page, usage)`. The same input in any order gives the same output.
- `display_name()` returns the product string, or `Unknown device` when there is none.
- `HidDiscovery` never reads the serial number.

- [ ] **Step 1: Write failing tests** in `device.rs`:

```rust
#[test] fn groups_interfaces_of_one_device()      // 3 InterfaceInfo with 046d:c547 → 1 PhysicalDevice with 3 interfaces
#[test] fn separates_different_products()         // 046d:c547 and 046d:c24f → 2 devices, c24f first
#[test] fn takes_first_non_empty_strings()        // product None, Some("  "), Some("G29") → Some("G29")
#[test] fn output_is_order_independent()          // reversed input == same output
#[test] fn display_name_falls_back()              // product None → "Unknown device"
#[test] fn empty_input_gives_empty_output()
```

and in `discovery.rs`: `mock_returns_its_interfaces()`.

- [ ] **Step 2:** Run `cargo test -p anygear-core`. Expected: fails to compile (types missing).
- [ ] **Step 3:** Implement `device.rs` and `discovery.rs` to the signatures above. `HidDiscovery::enumerate` maps each `hidapi` device entry to `InterfaceInfo`, converting the path to a lossy UTF-8 string.
- [ ] **Step 4:** Run `cargo test -p anygear-core`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(core): device model and HID discovery`.

---

### Task 3: Protocol, endpoint and client (`anygear-ipc`)

**Files:**
- Create: `crates/anygear-ipc/src/protocol.rs`, `endpoint.rs`, `client.rs`
- Modify: `crates/anygear-ipc/src/lib.rs`, `crates/anygear-ipc/Cargo.toml`
- Test: unit tests in `protocol.rs` and `endpoint.rs` (the client is exercised in Task 4)

**Interfaces:**
- Consumes: nothing from `anygear-core` (the IPC crate carries JSON values; callers choose the types).
- Produces:

```rust
// protocol.rs
pub const METHOD_DEVICES_LIST: &str = "devices.list";
pub const METHOD_SERVICE_STATUS: &str = "service.status";
pub const PARSE_ERROR: i32 = -32700;
pub const INVALID_REQUEST: i32 = -32600;
pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INTERNAL_ERROR: i32 = -32603;

pub struct Request  { pub jsonrpc: String, pub id: u64, pub method: String, #[serde(default)] pub params: serde_json::Value }
pub struct Response { pub jsonrpc: String, pub id: Option<u64>, pub result: Option<serde_json::Value>, pub error: Option<RpcError> }
pub struct RpcError { pub code: i32, pub message: String }
pub struct ServiceStatus { pub version: String }
impl Request  { pub fn new(id: u64, method: &str, params: serde_json::Value) -> Self; }
impl Response { pub fn ok(id: u64, result: serde_json::Value) -> Self; pub fn err(id: Option<u64>, code: i32, message: impl Into<String>) -> Self; }

// endpoint.rs
pub struct Endpoint(/* private */);
impl Endpoint {
    pub fn default_for_user() -> std::io::Result<Endpoint>;
    pub fn for_test(unique: &str) -> Endpoint;
    pub fn as_str(&self) -> &str;
}

// client.rs
pub struct Client { /* private */ }
impl Client {
    pub async fn connect(endpoint: &Endpoint) -> std::io::Result<Client>;
    pub async fn call<T: serde::de::DeserializeOwned>(&mut self, method: &str, params: serde_json::Value) -> Result<T, ClientError>;
    pub async fn send_raw_line(&mut self, line: &str) -> Result<Response, ClientError>;  // for tests of malformed input
}
#[derive(thiserror::Error, Debug)]
pub enum ClientError { Io(#[from] std::io::Error), Rpc { code: i32, message: String }, Protocol(String) }
```

Rules:
- `Response` serialises exactly one of `result` or `error`; the absent one is omitted, not `null`. `jsonrpc` is always `"2.0"`.
- `Endpoint::default_for_user()`:
  - Windows: pipe name `anygear-<username>` (username from the `USERNAME` environment variable).
  - Linux: `$XDG_RUNTIME_DIR/anygear/anygeard.sock`, falling back to `$HOME/.anygear/anygeard.sock`.
  - macOS: `$HOME/Library/Application Support/AnyGear/anygeard.sock`.
  - On Unix the parent directory is created with mode `0700`.
- `Endpoint::for_test(unique)`: Windows pipe `anygear-test-<unique>`; Unix a socket path inside `std::env::temp_dir()`.
- `Client` assigns request ids starting at 1 and rejects a response whose id does not match with `ClientError::Protocol`.

- [ ] **Step 1: Write failing tests:**

```rust
// protocol.rs
#[test] fn request_round_trips()                  // serialise then deserialise equals original
#[test] fn request_params_default_to_null()       // {"jsonrpc":"2.0","id":1,"method":"devices.list"} parses
#[test] fn ok_response_omits_error()              // JSON has "result", has no "error" key
#[test] fn err_response_omits_result()            // JSON has "error":{"code":-32601,...}, no "result" key
// endpoint.rs
#[test] fn test_endpoints_differ_by_name()        // for_test("a") != for_test("b")
#[cfg(unix)] #[test] fn default_dir_is_user_only()   // parent dir mode & 0o777 == 0o700
```

- [ ] **Step 2:** Run `cargo test -p anygear-ipc`. Expected: fails to compile.
- [ ] **Step 3:** Implement the three modules. The client uses `interprocess`'s tokio local socket stream, writes one line per request and reads one line per response.
- [ ] **Step 4:** Run `cargo test -p anygear-ipc`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(ipc): JSON-RPC protocol, endpoint and client`.

---

### Task 4: The service (`anygear-daemon`)

**Files:**
- Create: `crates/anygear-daemon/src/handlers.rs`, `crates/anygear-daemon/tests/ipc.rs`
- Modify: `crates/anygear-daemon/src/lib.rs`, `src/main.rs`, `Cargo.toml`

**Interfaces:**
- Consumes: `Discovery`, `HidDiscovery`, `MockDiscovery`, `group_devices`, `PhysicalDevice` (Task 2); `Endpoint`, `Client`, `Request`, `Response`, constants, `ServiceStatus` (Task 3).
- Produces:

```rust
// lib.rs
pub async fn bind(endpoint: &Endpoint) -> Result<Server, ServeError>;      // claims the endpoint
impl Server { pub async fn run(self, discovery: std::sync::Arc<dyn Discovery>) -> std::io::Result<()>; }
pub async fn serve(endpoint: Endpoint, discovery: std::sync::Arc<dyn Discovery>) -> Result<(), ServeError>;  // bind then run
#[derive(thiserror::Error, Debug)]
pub enum ServeError { AlreadyRunning, Io(#[from] std::io::Error) }

// handlers.rs
pub async fn handle_line(line: &str, discovery: &std::sync::Arc<dyn Discovery>) -> Response;
```

Behaviour:
- `bind` claims the endpoint; `run` handles each connection in its own task, reading lines until the client disconnects. They are separate so a test knows the service is listening before it connects. `serve` returns only on a bind error.
- If the endpoint is already served by a live process, `serve` returns `ServeError::AlreadyRunning`. On Unix a leftover socket file with nothing listening is removed and binding proceeds.
- `handle_line`: invalid JSON → `PARSE_ERROR` with `id: None`; valid JSON that is not a request → `INVALID_REQUEST`; unknown method → `METHOD_NOT_FOUND`; `devices.list` → `Vec<PhysicalDevice>` from `group_devices(discovery.enumerate())`, run on a blocking thread; a `DiscoveryError` → `INTERNAL_ERROR` carrying its message; `service.status` → `ServiceStatus { version: env!("CARGO_PKG_VERSION") }`.
- `main`: serve `Endpoint::default_for_user()` with `HidDiscovery`. On `AlreadyRunning` print `anygeard is already running` to stderr and exit with code 2. Other errors exit with code 1.

- [ ] **Step 1: Write failing integration tests** in `tests/ipc.rs`. Each test calls `bind` then spawns `run` on `Endpoint::for_test(<test name + process id>)` with a `MockDiscovery`, then connects a `Client`.

```rust
#[tokio::test] async fn lists_devices()            // mock with 2 products → call devices.list → Vec<PhysicalDevice> of len 2, names match
#[tokio::test] async fn reports_status()           // service.status → version == env!("CARGO_PKG_VERSION")
#[tokio::test] async fn unknown_method_keeps_connection()   // "nope" → ClientError::Rpc{code:-32601}; then service.status succeeds on the same client
#[tokio::test] async fn malformed_json_keeps_connection()   // send_raw_line("{not json") → error.code == -32700; then service.status succeeds
#[tokio::test] async fn two_clients_at_once()      // two clients both get devices.list answered
#[tokio::test] async fn second_server_is_rejected()         // second serve() on the same endpoint → Err(ServeError::AlreadyRunning); first still answers
#[tokio::test] async fn empty_device_list()        // mock with none → empty Vec, not an error
```

- [ ] **Step 2:** Run `cargo test -p anygear-daemon`. Expected: fails to compile.
- [ ] **Step 3:** Implement `handlers.rs`, `serve` and `main.rs`.
- [ ] **Step 4:** Run `cargo test -p anygear-daemon`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(daemon): serve devices.list and service.status`.

---

### Task 5: The command-line tool (`anygear-cli`)

**Files:**
- Create: `crates/anygear-cli/src/connect.rs`, `crates/anygear-cli/src/render.rs`
- Modify: `crates/anygear-cli/src/main.rs`, `Cargo.toml`
- Test: unit tests in `render.rs` and `connect.rs`

**Interfaces:**
- Consumes: `Client`, `Endpoint`, method constants, `ServiceStatus` (Task 3); `PhysicalDevice` (Task 2).
- Produces:

```rust
// connect.rs
pub async fn connect_or_start(endpoint: &Endpoint, daemon: Option<std::path::PathBuf>) -> Result<Client, ConnectError>;
pub fn find_daemon() -> Option<std::path::PathBuf>;
#[derive(thiserror::Error, Debug)]
pub enum ConnectError { DaemonNotFound, StartTimedOut, Io(#[from] std::io::Error) }

// render.rs
pub fn render_table(devices: &[PhysicalDevice]) -> String;
pub fn render_json(devices: &[PhysicalDevice]) -> String;
```

Behaviour:
- Commands: `anygear list [--json]` and `anygear status`.
- `connect_or_start`: try to connect; if that fails and `daemon` is `Some`, start it detached with no console window and no inherited stdio, then retry connecting every 100 ms for up to 3 seconds; then `StartTimedOut`. If `daemon` is `None`, return `DaemonNotFound` immediately.
- `find_daemon`: `anygeard` (with `.exe` on Windows) in the same directory as the running executable, else the first match on `PATH`.
- `render_table`: a header row `ID  NAME  MANUFACTURER  INTERFACES` and one row per device, columns padded to the widest value. ID is `vvvv:pppp` in lowercase hex. Missing name is `Unknown device`; missing manufacturer is `-`. For no devices it returns exactly `No devices found.`
- `render_json`: pretty-printed JSON array of `PhysicalDevice`.
- `status` prints `anygeard <version> is running`.
- Exit codes: 0 success; 1 for any failure, with a one-line message on stderr. `DaemonNotFound` prints `Could not start the AnyGear service: anygeard was not found.` `StartTimedOut` prints `Could not start the AnyGear service: it did not respond within 3 seconds.`

- [ ] **Step 1: Write failing tests:**

```rust
// render.rs
#[test] fn table_has_header_and_one_row_per_device()
#[test] fn table_formats_id_as_lowercase_hex()     // 0x046D, 0xC547 → "046d:c547"
#[test] fn table_shows_unknown_and_dash()          // product None, manufacturer None → "Unknown device", "-"
#[test] fn table_for_no_devices()                  // == "No devices found."
#[test] fn json_round_trips()                      // parse render_json output back to Vec<PhysicalDevice>, equals input
// connect.rs
#[tokio::test] async fn missing_daemon_fails_fast()   // unused test endpoint, daemon None → Err(DaemonNotFound) in under 1 second
#[tokio::test] async fn dead_daemon_times_out()       // daemon Some(path to a program that exits at once) → Err(StartTimedOut) in under 5 seconds
```

For `dead_daemon_times_out`, use the test binary's own path with an argument that makes it exit, or any always-present no-op program for the OS.

- [ ] **Step 2:** Run `cargo test -p anygear-cli`. Expected: fails to compile.
- [ ] **Step 3:** Implement `render.rs`, `connect.rs` and `main.rs` (argument parsing with `clap` derive).
- [ ] **Step 4:** Run `cargo test -p anygear-cli`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(cli): anygear list and status`.

---

### Task 6: End-to-end check and CI

**Files:**
- Modify: `README.md` (add a "Try it" section with the two commands)

- [ ] **Step 1:** Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Expected: all clean.
- [ ] **Step 2:** With no service running, run `cargo build --workspace` then `target/debug/anygear list`. Expected: the service starts by itself and a table appears that includes the Logitech receiver or mouse (`046d:…`) and the connected keyboards and wheel.
- [ ] **Step 3:** Run `target/debug/anygear status`. Expected: `anygeard 0.1.0 is running`.
- [ ] **Step 4:** Run `target/debug/anygeard` a second time by hand. Expected: `anygeard is already running`, exit code 2.
- [ ] **Step 5:** Run `target/debug/anygear list --json`. Expected: valid JSON, and no serial number anywhere in it.
- [ ] **Step 6:** Commit `docs: how to try milestone 0`, push, and confirm the CI run is green on all three OSes.
- [ ] **Step 7:** On the Mac: clone, `cargo build --workspace`, `target/debug/anygear list`. Expected: connected devices listed. (Needs the owner; record the result in the README status line.)

## Known limits carried to later milestones

- No hotplug notifications; each `devices.list` enumerates afresh.
- No auto-start at login and no installers (milestones 2 and 5).
- On Windows the named pipe uses the default access rules, which stop other users sending requests but are not yet an explicit current-user-only rule. Tighten before the first release (milestone 5).
- No Linux udev rules yet; enumeration does not need them, opening devices (milestone 1) will.
