# HTTP API Specification

## Purpose

RESTful API for thermal printer operations using Warp framework.
## Requirements
### Requirement: Server Binding

The system SHALL bind HTTP server to localhost only on configurable port.

**Implementation:** `src/server.rs:15-25`

```rust
pub async fn run_with_port(service: PrinterService, print_log: Arc<Mutex<PrintLog>>, port: u16) {
    // Health check task (every 30 seconds)
    let health_service = service.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            health_service.check_connection().await;
        }
    });

    let routes = routes(service, print_log);
    warp::serve(routes).run(([127, 0, 0, 1], port)).await;
}
```

#### Scenario: Server starts on configured port
- **WHEN** service starts with port 55000 (default)
- **THEN** HTTP server listens on `127.0.0.1:55000`

#### Scenario: Background health check
- **WHEN** server is running
- **THEN** health check runs every 30 seconds to verify printer connection

#### Scenario: Localhost-only binding
- **WHEN** external network attempts connection
- **THEN** connection is refused (security: localhost only)

---

### Requirement: CORS Configuration

The system SHALL allow cross-origin requests for browser-based consumers.

**Implementation:** `src/routes/mod.rs:15-22`

```rust
pub fn cors() -> warp::cors::Cors {
    warp::cors()
        .allow_any_origin()
        .allow_methods(vec![Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(vec!["Content-Type", "Authorization", "Accept", "Origin"])
        .build()
}
```

#### Scenario: REIKA browser app makes request
- **WHEN** SvelteKit app at `http://localhost:5173` calls API
- **THEN** CORS headers allow the request (`Access-Control-Allow-Origin: *`)

#### Scenario: Preflight OPTIONS request
- **WHEN** browser sends OPTIONS preflight
- **THEN** server responds with allowed methods and headers

---

### Requirement: Status Check Endpoint (GET /print/test)

GET /print/test SHALL return HTTP 200 with the existing is_connected boolean and optional error field from the cached health snapshot without issuing USB I/O. The boolean SHALL be true for fresh available transport with no known blocking physical fault, including unsupported physical readiness, and false for unavailable or stale transport or a known blocking fault. It SHALL NOT claim physical completion or paper readiness solely from a successful USB write.

#### Scenario: Printer connected
- **WHEN** fresh transport is available with no known blocking fault
- **THEN** GET /print/test returns 200 with is_connected true

#### Scenario: Printer disconnected
- **WHEN** the printer transport is unavailable
- **THEN** GET /print/test returns 200 with is_connected false and a descriptive error

#### Scenario: USB operation blocked
- **WHEN** a native USB operation is blocked for 5 seconds in the test backend
- **THEN** GET /print/test answers from cache within the 250 ms test budget

### Requirement: Test Print Endpoint (POST /print/test)

The system SHALL provide endpoint to execute test print operations.

**Implementation:** `src/handlers/print.rs:25-55`, `src/routes/print.rs:38-57`

```rust
pub async fn handle_test_print(
    service: PrinterService,
    print_log: Arc<Mutex<PrintLog>>,
    request: PrinterTestSchema,
) -> Result<impl Reply, Infallible> {
    match service.print_test(request).await {
        Ok(()) => {
            notify_print_success("Test print");
            if let Ok(mut log) = print_log.lock() {
                log.add_success("Test print".to_string());
            }
            Ok(warp::reply::with_status(
                json(&StatusResponse::success()),
                StatusCode::OK,
            ))
        }
        Err(e) => {
            let status = e.status_code();
            let error_msg = e.to_string();
            notify_print_error("Test print", &error_msg);
            if let Ok(mut log) = print_log.lock() {
                log.add_error("Test print".to_string(), error_msg);
            }
            Ok(warp::reply::with_status(
                json(&e.to_response(false)),
                status,
            ))
        }
    }
}
```

#### Scenario: Test page print
- **WHEN** POST `/print/test` with `{"test_page": true, "test_line": ""}`
- **THEN** prints full test pattern (bold, underline, reverse, sizes) and returns `200 OK`

#### Scenario: Custom test line
- **WHEN** POST `/print/test` with `{"test_page": false, "test_line": "Hello World"}`
- **THEN** prints "Hello World" with cut and returns `200 OK`

#### Scenario: Test print logged
- **WHEN** test print completes (success or error)
- **THEN** entry added to print_log.json with timestamp and status

---

### Requirement: Print Commands Endpoint (POST /print)

The system SHALL provide endpoint to execute arbitrary ESC/POS commands.

**Implementation:** `src/handlers/print.rs:57-102`, `src/routes/print.rs:59-76`

```rust
pub async fn handle_print(
    service: PrinterService,
    print_log: Arc<Mutex<PrintLog>>,
    body: serde_json::Value,
) -> Result<impl Reply, Infallible> {
    let commands: Commands = match serde_json::from_value(body) {
        Ok(c) => c,
        Err(e) => {
            let error_msg = format!("Invalid input: {}", e);
            if let Ok(mut log) = print_log.lock() {
                log.add_error("Print job".to_string(), error_msg.clone());
            }
            return Ok(warp::reply::with_status(
                json(&StatusResponse::error(false, error_msg)),
                StatusCode::BAD_REQUEST,
            ));
        }
    };

    let cmd_count = commands.commands.len();
    let commands_for_log = commands.commands.clone();
    match service.execute_commands(commands).await {
        Ok(()) => {
            let summary = format!("Print job ({} commands)", cmd_count);
            notify_print_success(&summary);
            if let Ok(mut log) = print_log.lock() {
                log.add_success_with_commands(summary, commands_for_log);
            }
            Ok(warp::reply::with_status(
                json(&StatusResponse::success()),
                StatusCode::OK,
            ))
        }
        Err(e) => {
            let status = e.status_code();
            let error_msg = e.to_string();
            notify_print_error("Print job", &error_msg);
            if let Ok(mut log) = print_log.lock() {
                log.add_error_with_commands(
                    format!("Print job ({} commands)", cmd_count),
                    error_msg,
                    commands_for_log,
                );
            }
            Ok(warp::reply::with_status(
                json(&e.to_response(false)),
                status,
            ))
        }
    }
}
```

#### Scenario: Valid print request
- **WHEN** POST `/print` with valid commands JSON
- **THEN** executes commands and returns `200 OK` with `{"is_connected": true}`

#### Scenario: Invalid JSON
- **WHEN** POST `/print` with malformed JSON
- **THEN** returns `400 BAD_REQUEST` with `{"is_connected": false, "error": "Invalid input: ..."}`

#### Scenario: Print with commands logged
- **WHEN** print job completes successfully
- **THEN** log entry includes command list for receipt preview in GUI

---

### Requirement: Response Schema

The system SHALL use consistent StatusResponse for all endpoints.

**Implementation:** `src/models/response.rs`

```rust
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StatusResponse {
    pub is_connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl StatusResponse {
    pub fn success() -> Self {
        Self { is_connected: true, error: None }
    }

    pub fn disconnected(error: impl Into<String>) -> Self {
        Self { is_connected: false, error: Some(error.into()) }
    }

    pub fn error(is_connected: bool, error: impl Into<String>) -> Self {
        Self { is_connected, error: Some(error.into()) }
    }
}
```

#### Scenario: Success response (error omitted)
- **WHEN** operation succeeds
- **THEN** response is `{"is_connected": true}` (no `error` field)

#### Scenario: Error response (error included)
- **WHEN** operation fails
- **THEN** response is `{"is_connected": false, "error": "message"}`

---

### Requirement: Error Status Code Mapping

The system SHALL map AppError variants to appropriate HTTP status codes.

**Implementation:** `src/error.rs:15-35`

```rust
#[derive(Debug)]
pub enum AppError {
    InvalidInput(String),
    PrinterError(String),
    Internal(String),
}

impl AppError {
    pub fn status_code(&self) -> StatusCode {
        match self {
            AppError::InvalidInput(_) => StatusCode::BAD_REQUEST,           // 400
            AppError::PrinterError(_) | AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR, // 500
        }
    }

    pub fn to_response(&self, is_connected: bool) -> StatusResponse {
        StatusResponse::error(is_connected, self.to_string())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::InvalidInput(msg) => write!(f, "Invalid input: {}", msg),
            AppError::PrinterError(msg) => write!(f, "Printer error: {}", msg),
            AppError::Internal(msg) => write!(f, "Internal error: {}", msg),
        }
    }
}
```

#### Scenario: Invalid input error
- **WHEN** request has invalid JSON or parameters
- **THEN** returns HTTP 400 with `"Invalid input: {details}"`

#### Scenario: Printer error
- **WHEN** a printer operation fails during its single attempt
- **THEN** returns HTTP 500 with `"Printer error: {details}"`
- **AND** it does not imply that the printer received no bytes or produced no paper

### Requirement: Phase-aware Print Failure Details

For a printer I/O failure during POST `/print` or POST `/print/reprint`, the response SHALL preserve the existing `is_connected` and `error` fields and include a `print_failure` object with the generated print ID, failure phase, completed command count, total command count, and a conservative `content_may_have_printed` boolean. A command index and command name MAY be included when the failure occurs while executing a command. The object SHALL NOT include receipt contents or raw command parameters.

#### Scenario: Final cutter transfer fails
- **WHEN** all commands in the submitted receipt have completed but the final cut fails
- **THEN** the HTTP error includes `phase: "cut"`, the print ID, and completed/total command counts
- **AND** `content_may_have_printed` is true
- **AND** the service does not replay the submitted command stream

#### Scenario: Command transfer fails
- **WHEN** a command fails during a print attempt
- **THEN** the HTTP error identifies the command index and execution phase
- **AND** `content_may_have_printed` is conservatively true
- **AND** the error details contain no receipt text or command parameters

### Requirement: Build Identity in Diagnostics

GET `/health` and the diagnostic export SHALL report the service version, full source commit, and build-tree cleanliness (`true`, `false`, or `null` when Git metadata is unavailable). The health response SHALL remain a liveness response and SHALL NOT perform printer I/O.

#### Scenario: Release build identity
- **WHEN** a clean source revision is built
- **THEN** `/health` and the diagnostic export identify its full commit and report `build_dirty: false`

#### Scenario: Local modified build
- **WHEN** the service is built with local source changes
- **THEN** diagnostics report the base commit and `build_dirty: true`

---

### Requirement: System Notifications on Print Events

The system SHALL trigger Windows toast notifications for print outcomes.

**Implementation:** `src/app/notifications.rs`

```rust
pub fn notify_print_success(summary: &str) {
    let _ = Notification::new()
        .appname("REIKA Printer Service")
        .summary("Print Completed")
        .body(&format!("{} printed successfully", summary))
        .timeout(3000)
        .show();
}

pub fn notify_print_error(summary: &str, error: &str) {
    let _ = Notification::new()
        .appname("REIKA Printer Service")
        .summary("Print Failed")
        .body(&format!("{}: {}", summary, error))
        .timeout(5000)
        .show();
}
```

#### Scenario: Success notification
- **WHEN** print job completes successfully
- **THEN** Windows toast shows "Print Completed" for 3 seconds

#### Scenario: Error notification
- **WHEN** print job fails
- **THEN** Windows toast shows "Print Failed" with error for 5 seconds

---

### Requirement: Request Body Schemas

The system SHALL validate request bodies against defined schemas.

**Implementation:** `src/models/request.rs`

```rust
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PrinterTestSchema {
    test_page: bool,
    test_line: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Commands {
    pub commands: Vec<Command>,
}
```

#### Scenario: Test print request validation
- **WHEN** POST `/print/test` with `{"test_page": true, "test_line": "text"}`
- **THEN** deserializes to `PrinterTestSchema`

#### Scenario: Commands request validation
- **WHEN** POST `/print` with `{"commands": [...]}`
- **THEN** deserializes to `Commands` with vector of `Command` enums

---

### Requirement: Reprint Endpoint

The system SHALL expose a `POST /print/reprint` endpoint that accepts the same JSON format as `POST /print`:

```json
{
  "commands": [
    { "command": "Init" },
    { "command": "Writeln", "parameters": "Hello" },
    { "command": "PrintCut" }
  ]
}
```

The endpoint SHALL inject reprint markers at top, middle, and bottom of the command stream and execute the modified commands on the printer.

The endpoint SHALL return the standard `StatusResponse` format:
- `200 OK` with `{ "is_connected": true }` on success
- `400 Bad Request` with error details for malformed input
- `500 Internal Server Error` for printer failures

The endpoint SHALL NOT log the reprint operation to the print log.

The endpoint SHALL trigger a Windows toast notification on completion (success or failure) with the prefix "Reprint" to distinguish from regular prints.

#### Scenario: Successful reprint via API
- **WHEN** a valid `POST /print/reprint` request is received with an array of ESC/POS commands
- **THEN** the system injects reprint markers, executes the commands on the printer, and returns `{ "is_connected": true }` with status 200

#### Scenario: Invalid reprint request
- **WHEN** a `POST /print/reprint` request is received with malformed JSON
- **THEN** the system returns status 400 with `{ "is_connected": false, "error": "Invalid input: ..." }`

#### Scenario: Reprint not logged
- **WHEN** a reprint is executed successfully
- **THEN** the print log file (`print_log.json`) is not modified and the GUI print log panel does not show a new entry

### Requirement: Detailed Printer Status Endpoint

GET /printer/status SHALL return a cached JSON snapshot containing transport, readiness, busy, status_capability, reason, connection generation, observation timestamps, and staleness. It SHALL perform no USB I/O and SHALL remain responsive during discovery, printing, and recovery. Service GET /health SHALL remain the independent watchdog liveness probe.

#### Scenario: Output-only printer
- **WHEN** transport is available without verified status capability
- **THEN** the detailed response distinguishes available transport from unknown readiness

#### Scenario: Blocked native call
- **WHEN** the test backend blocks a USB write for 5 seconds
- **THEN** the detailed endpoint responds within 250 ms from cache

### Requirement: Bounded Print Admission

Print and API reprint requests exceeding the 32-request pending capacity SHALL receive HTTP 503 with is_connected false and a descriptive error before any USB output. Accepted requests SHALL retain existing success response semantics.

#### Scenario: Pending queue full
- **WHEN** another print is submitted with no pending slot available
- **THEN** it is rejected before transmission without disturbing accepted jobs

### Requirement: Print Contract Preflight

POST /print and POST /print/reprint SHALL validate complete command payloads before any printer side effect. Malformed JSON, unknown command tags, and invalid command parameters SHALL return HTTP 400 with the existing `is_connected: false` and string `error` response fields. Request bodies larger than 4 MiB SHALL return HTTP 413 with those same response fields. Printer errors during a print attempt SHALL return to the requester without replaying the full command stream; transport recovery SHALL prepare the service for later requests.

#### Scenario: Valid consumer extensions
- **WHEN** a valid payload contains BitImage, CashDrawerPulse, Maxicode, or legacy boolean Italic
- **THEN** either endpoint accepts the command contract
- **AND** successful execution returns HTTP 200 with is_connected true

#### Scenario: Invalid late command
- **WHEN** a job starts with valid printable text but contains an invalid image later
- **THEN** HTTP 400 is returned before any job bytes are sent to USB

#### Scenario: Malformed JSON before handler dispatch
- **WHEN** a request body is syntactically invalid JSON
- **THEN** the rejection uses HTTP 400 and the standard JSON error fields

#### Scenario: Oversized body
- **WHEN** the request exceeds 4 MiB
- **THEN** HTTP 413 is returned with the standard JSON error fields and no USB output

## API Reference

### Endpoints

| Method | Path | Request Body | Success Response | Error Response |
|--------|------|--------------|------------------|----------------|
| GET | `/print/test` | None | `{"is_connected": true}` | `{"is_connected": false, "error": "..."}` |
| POST | `/print/test` | `PrinterTestSchema` | `{"is_connected": true}` | `{"is_connected": false, "error": "..."}` |
| POST | `/print` | `Commands` | `{"is_connected": true}` | `{"is_connected": false, "error": "..."}` |

### HTTP Status Codes

| Code | Meaning | When Used |
|------|---------|-----------|
| 200 | OK | Successful operation (including offline status check) |
| 400 | Bad Request | Invalid JSON, missing fields, unknown command |
| 500 | Internal Server Error | Printer I/O failure; output may be partial or complete and the request is not replayed |

### CORS Headers

```
Access-Control-Allow-Origin: *
Access-Control-Allow-Methods: GET, POST, OPTIONS
Access-Control-Allow-Headers: Content-Type, Authorization, Accept, Origin
```

---

## Design Decisions

### Infallible Handler Pattern

Handlers return `Result<impl Reply, Infallible>`:

```rust
pub async fn handle_print(...) -> Result<impl Reply, Infallible>
```

This ensures:
1. All errors are converted to HTTP responses
2. No panics escape to client
3. Consistent error handling

### Print Log for GUI

Commands are stored with log entries:

```rust
log.add_success_with_commands(summary, commands_for_log);
```

This enables:
1. Receipt preview in GUI
2. Audit trail for troubleshooting
3. Persistent history across restarts

### Status Check Always Returns 200

Even when printer is offline, status endpoint returns 200:

```rust
Ok(warp::reply::with_status(json(&response), StatusCode::OK))
```

Rationale:
1. Request itself succeeded
2. `is_connected: false` indicates printer state
3. Simplifies client error handling
