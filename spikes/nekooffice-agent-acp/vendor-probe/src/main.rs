//! NKO-104/105 dependency-closure vendor probe for `agent-client-protocol` 2.1.0.
//! Feasibility spike, not product code: link the pinned SDK, round-trip key ACP
//! v1 types, and run a minimal in-memory session over `Channel::duplex()`
//! (no child process, no network, no filesystem writes).

use std::error::Error;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::schema::v1::{
    AgentCapabilities, CancelNotification, ConfigOptionUpdate, ContentBlock, ContentChunk,
    Implementation, InitializeRequest, InitializeResponse, NewSessionRequest, NewSessionResponse,
    PermissionOption, PermissionOptionId, PermissionOptionKind, PromptRequest, PromptResponse,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionConfigOption, SessionConfigOptionValue,
    SessionConfigSelectOption, SessionConfigValueId, SessionNotification, SessionUpdate,
    SetSessionConfigOptionRequest, SetSessionConfigOptionResponse, StopReason, TextContent,
    ToolCallId, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol::{
    Agent, Channel, Client, Responder, on_receive_notification, on_receive_request,
};
use serde::{Deserialize, Serialize};

/// Direct serde use (derive feature) so the probe links the proposed runtime
/// dependency instead of relying only on the SDK's transitive copy.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct ProbeText {
    role: String,
    text: String,
}
fn config_options(select_value: &str, toggle_value: bool) -> Vec<SessionConfigOption> {
    vec![
        SessionConfigOption::select(
            "mode",
            "Mode",
            SessionConfigValueId::new(select_value),
            vec![
                SessionConfigSelectOption::new("fast", "Fast"),
                SessionConfigSelectOption::new("balanced", "Balanced"),
            ],
        ),
        SessionConfigOption::boolean("yolo", "YOLO", toggle_value),
    ]
}
fn check_type_roundtrips() -> Result<(), Box<dyn Error>> {
    let text = ProbeText { role: "user".into(), text: "hello".into() };
    let text_json = serde_json::to_string(&text)?;
    assert_eq!(serde_json::from_str::<ProbeText>(&text_json)?, text);

    let init = InitializeRequest::new(ProtocolVersion::V1);
    let init_json = serde_json::to_value(&init)?;
    assert_eq!(init_json["protocolVersion"], 1);
    assert_eq!(serde_json::from_value::<InitializeRequest>(init_json)?, init);

    let new_session =
        NewSessionResponse::new("sess-1").config_options(config_options("balanced", false));
    let new_session_json = serde_json::to_value(&new_session)?;
    let new_session_rt = serde_json::from_value::<NewSessionResponse>(new_session_json.clone())?;
    assert_eq!(new_session_rt, new_session);
    assert_eq!(new_session_rt.config_options.as_ref().map(Vec::len), Some(2));
    assert_eq!(new_session_json["configOptions"][0]["type"], "select");
    assert_eq!(new_session_json["configOptions"][1]["type"], "boolean");

    // Typed config write shapes from the frozen card: select uses ValueId and
    // toggle uses {"type":"boolean","value":true|false}.
    let select_req = SetSessionConfigOptionRequest::new(
        "sess-1",
        "mode",
        SessionConfigOptionValue::value_id("fast"),
    );
    let select_json = serde_json::to_value(&select_req)?;
    assert_eq!(select_json["configId"], "mode");
    assert_eq!(select_req.value.as_value_id().map(|id| id.0.as_ref()), Some("fast"));
    assert_eq!(
        serde_json::from_value::<SetSessionConfigOptionRequest>(select_json.clone())?,
        select_req
    );

    let toggle_req = SetSessionConfigOptionRequest::new(
        "sess-1",
        "yolo",
        SessionConfigOptionValue::boolean(true),
    );
    let toggle_json = serde_json::to_value(&toggle_req)?;
    assert_eq!(toggle_json["type"], "boolean");
    assert_eq!(toggle_json["value"], true);
    assert_eq!(toggle_req.value.as_bool(), Some(true));
    assert_eq!(
        serde_json::from_value::<SetSessionConfigOptionRequest>(toggle_json.clone())?,
        toggle_req
    );

    let permission_request = RequestPermissionRequest::new(
        "sess-1",
        ToolCallUpdate::new(
            ToolCallId::new("call-1"),
            ToolCallUpdateFields::new().title("Write probe file"),
        ),
        vec![
            PermissionOption::new(
                PermissionOptionId::new("allow-once"),
                "Allow once",
                PermissionOptionKind::AllowOnce,
            ),
            PermissionOption::new(
                PermissionOptionId::new("reject-once"),
                "Reject once",
                PermissionOptionKind::RejectOnce,
            ),
        ],
    );
    let permission_json = serde_json::to_value(&permission_request)?;
    let permission_rt = serde_json::from_value::<RequestPermissionRequest>(permission_json)?;
    assert_eq!(permission_rt.options.len(), 2);
    assert_eq!(permission_rt.options[0].kind, PermissionOptionKind::AllowOnce);

    let selected = RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
        SelectedPermissionOutcome::new("allow-once"),
    ));
    let selected_json = serde_json::to_value(&selected)?;
    assert_eq!(selected_json["outcome"]["outcome"], "selected");
    assert_eq!(
        serde_json::from_value::<RequestPermissionResponse>(selected_json)?,
        selected
    );

    let cancelled = RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
    let cancelled_json = serde_json::to_value(&cancelled)?;
    assert_eq!(cancelled_json["outcome"]["outcome"], "cancelled");
    assert_eq!(
        serde_json::from_value::<RequestPermissionResponse>(cancelled_json)?,
        cancelled
    );

    let prompt = PromptRequest::new(
        "sess-1",
        vec![ContentBlock::Text(TextContent::new("hello probe"))],
    );
    assert_eq!(
        serde_json::from_value::<PromptRequest>(serde_json::to_value(&prompt)?)?,
        prompt
    );

    let notification = SessionNotification::new(
        "sess-1",
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(
            TextContent::new("probe reply"),
        ))),
    );
    assert_eq!(
        serde_json::from_value::<SessionNotification>(serde_json::to_value(&notification)?)?,
        notification
    );

    let config_update = SessionNotification::new(
        "sess-1",
        SessionUpdate::ConfigOptionUpdate(ConfigOptionUpdate::new(config_options("fast", true))),
    );
    assert_eq!(
        serde_json::from_value::<SessionNotification>(serde_json::to_value(&config_update)?)?,
        config_update
    );

    let cancel = CancelNotification::new("sess-1");
    assert_eq!(
        serde_json::from_value::<CancelNotification>(serde_json::to_value(&cancel)?)?,
        cancel
    );

    println!("types: init/new-session/config/permission/prompt/notification/cancel roundtrip ok");
    println!("typed-config: select={select_json} boolean={toggle_json}");
    Ok(())
}

#[derive(Clone)]
struct RoundtripState {
    notifications: Arc<Mutex<Vec<SessionNotification>>>,
    captured_config: Arc<Mutex<Vec<serde_json::Value>>>,
    permission_outcome: Arc<Mutex<Option<RequestPermissionOutcome>>>,
    permission_done: Arc<tokio::sync::Notify>,
    cancel_count: Arc<Mutex<usize>>,
    cancel_done: Arc<tokio::sync::Notify>,
}

impl RoundtripState {
    fn new() -> Self {
        Self {
            notifications: Arc::new(Mutex::new(Vec::new())),
            captured_config: Arc::new(Mutex::new(Vec::new())),
            permission_outcome: Arc::new(Mutex::new(None)),
            permission_done: Arc::new(tokio::sync::Notify::new()),
            cancel_count: Arc::new(Mutex::new(0)),
            cancel_done: Arc::new(tokio::sync::Notify::new()),
        }
    }
}

fn run_in_memory_session() -> Result<(), Box<dyn Error>> {
    let state = RoundtripState::new();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let local = tokio::task::LocalSet::new();
    runtime.block_on(local.run_until(async {
        let (agent_channel, client_channel) = Channel::duplex();
        let agent_state = state.clone();
        let agent_task = tokio::task::spawn_local(async move {
            let agent = Agent
                .builder()
                .name("nekooffice-agent-acp-vendor-probe-agent")
                .on_receive_request(
                    async |request: InitializeRequest, responder: Responder<InitializeResponse>, _cx| {
                        responder.respond(
                            InitializeResponse::new(request.protocol_version)
                                .agent_capabilities(AgentCapabilities::new())
                                .agent_info(Implementation::new("probe-agent", "0.1.0")),
                        )
                    },
                    on_receive_request!(),
                )
                .on_receive_request(
                    async |_request: NewSessionRequest,
                           responder: Responder<NewSessionResponse>,
                           _cx| {
                        responder.respond(
                            NewSessionResponse::new("sess-1")
                                .config_options(config_options("balanced", false)),
                        )
                    },
                    on_receive_request!(),
                )
                .on_receive_request(
                    {
                        let captured = Arc::clone(&agent_state.captured_config);
                        async move |request: SetSessionConfigOptionRequest,
                                    responder: Responder<SetSessionConfigOptionResponse>,
                                    _cx| {
                            let wire = serde_json::to_value(&request)
                                .map_err(agent_client_protocol::util::internal_error)?;
                            captured.lock().unwrap().push(wire);
                            let (select_value, toggle_value) = match &request.value {
                                SessionConfigOptionValue::ValueId { value } => {
                                    (value.0.to_string(), false)
                                }
                                SessionConfigOptionValue::Boolean { value } => {
                                    ("balanced".to_string(), *value)
                                }
                                _ => {
                                    return Err(agent_client_protocol::util::internal_error(
                                        "unexpected config value variant",
                                    ));
                                }
                            };
                            responder.respond(SetSessionConfigOptionResponse::new(
                                config_options(&select_value, toggle_value),
                            ))
                        }
                    },
                    on_receive_request!(),
                )
                .on_receive_request(
                    {
                        let permission_outcome = Arc::clone(&agent_state.permission_outcome);
                        let permission_done = Arc::clone(&agent_state.permission_done);
                        async move |request: PromptRequest,
                                    responder: Responder<PromptResponse>,
                                    cx: agent_client_protocol::ConnectionTo<Client>| {
                            let session_id = request.session_id.clone();
                            cx.send_notification(SessionNotification::new(
                                session_id.clone(),
                                SessionUpdate::AgentMessageChunk(ContentChunk::new(
                                    ContentBlock::Text(TextContent::new("probe reply")),
                                )),
                            ))?;
                            cx.send_notification(SessionNotification::new(
                                session_id.clone(),
                                SessionUpdate::ConfigOptionUpdate(ConfigOptionUpdate::new(
                                    config_options("fast", true),
                                )),
                            ))?;

                            // A handler must not block the dispatch loop while
                            // awaiting a reverse request; spawn the permission call.
                            let permission_cx = cx.clone();
                            let permission_session = session_id.clone();
                            let outcome_slot = Arc::clone(&permission_outcome);
                            let done = Arc::clone(&permission_done);
                            cx.spawn(async move {
                                let response = permission_cx
                                    .send_request(RequestPermissionRequest::new(
                                        permission_session,
                                        ToolCallUpdate::new(
                                            ToolCallId::new("call-1"),
                                            ToolCallUpdateFields::new()
                                                .title("Write probe file"),
                                        ),
                                        vec![PermissionOption::new(
                                            PermissionOptionId::new("allow-once"),
                                            "Allow once",
                                            PermissionOptionKind::AllowOnce,
                                        )],
                                    ))
                                    .block_task()
                                    .await?;
                                *outcome_slot.lock().unwrap() = Some(response.outcome);
                                done.notify_one();
                                Ok(())
                            })?;

                            responder.respond(PromptResponse::new(StopReason::EndTurn))
                        }
                    },
                    on_receive_request!(),
                )
                .on_receive_notification(
                    {
                        let cancel_count = Arc::clone(&agent_state.cancel_count);
                        let cancel_done = Arc::clone(&agent_state.cancel_done);
                        async move |_notification: CancelNotification, _cx| {
                            *cancel_count.lock().unwrap() += 1;
                            cancel_done.notify_one();
                            Ok(())
                        }
                    },
                    on_receive_notification!(),
                );
            agent.connect_to(agent_channel).await
        });

        let notifications = Arc::clone(&state.notifications);
        let permission_done = Arc::clone(&state.permission_done);
        let cancel_done = Arc::clone(&state.cancel_done);
        let client_task = {
            let client = Client
                .builder()
                .name("nekooffice-agent-acp-vendor-probe-client")
                .on_receive_notification(
                    async move |notification: SessionNotification, _cx| {
                        notifications.lock().unwrap().push(notification);
                        Ok(())
                    },
                    on_receive_notification!(),
                )
                .on_receive_request(
                    async |request: RequestPermissionRequest,
                           responder: Responder<RequestPermissionResponse>,
                           _cx| {
                        let option_id = request
                            .options
                            .iter()
                            .find(|option| option.kind == PermissionOptionKind::AllowOnce)
                            .map(|option| option.option_id.clone())
                            .ok_or_else(|| {
                                agent_client_protocol::util::internal_error(
                                    "no allow_once option in permission request",
                                )
                            })?;
                        responder.respond(RequestPermissionResponse::new(
                            RequestPermissionOutcome::Selected(
                                SelectedPermissionOutcome::new(option_id),
                            ),
                        ))
                    },
                    on_receive_request!(),
                );

            client.connect_with(client_channel, async move |cx| {
                let init: InitializeResponse = cx
                    .send_request(InitializeRequest::new(ProtocolVersion::V1))
                    .block_task()
                    .await?;
                if init.protocol_version != ProtocolVersion::V1 {
                    return Err(agent_client_protocol::util::internal_error(
                        "initialize negotiated an unexpected protocol version",
                    ));
                }

                let new_session: NewSessionResponse = cx
                    .send_request(NewSessionRequest::new(PathBuf::from("/")))
                    .block_task()
                    .await?;
                let session_id = new_session.session_id.clone();
                if new_session.config_options.as_ref().map(Vec::len) != Some(2) {
                    return Err(agent_client_protocol::util::internal_error(
                        "session/new did not return the two probe options",
                    ));
                }

                let _ = cx
                    .send_request(SetSessionConfigOptionRequest::new(
                        session_id.clone(),
                        "mode",
                        SessionConfigOptionValue::value_id("fast"),
                    ))
                    .block_task()
                    .await?;
                let _ = cx
                    .send_request(SetSessionConfigOptionRequest::new(
                        session_id.clone(),
                        "yolo",
                        SessionConfigOptionValue::boolean(true),
                    ))
                    .block_task()
                    .await?;

                let prompt: PromptResponse = cx
                    .send_request(PromptRequest::new(
                        session_id.clone(),
                        vec![ContentBlock::Text(TextContent::new("hello probe"))],
                    ))
                    .block_task()
                    .await?;
                if prompt.stop_reason != StopReason::EndTurn {
                    return Err(agent_client_protocol::util::internal_error(
                        "prompt ended with an unexpected stop reason",
                    ));
                }

                // Wait for the spawned reverse permission round-trip and the
                // cancel notification before the client connection closes.
                tokio::time::timeout(Duration::from_secs(5), permission_done.notified())
                    .await
                    .map_err(|_| {
                        agent_client_protocol::util::internal_error("permission timed out")
                    })?;
                cx.send_notification(CancelNotification::new(session_id))?;
                tokio::time::timeout(Duration::from_secs(5), cancel_done.notified())
                    .await
                    .map_err(|_| {
                        agent_client_protocol::util::internal_error("cancel timed out")
                    })?;
                Ok::<(), agent_client_protocol::Error>(())
            })
        };

        client_task.await?;
        agent_task.await??;
        Ok::<(), Box<dyn Error>>(())
    }))?;

    let notifications = state.notifications.lock().unwrap();
    assert_eq!(notifications.len(), 2);
    let saw_text = notifications.iter().any(|notification| {
        matches!(
            &notification.update,
            SessionUpdate::AgentMessageChunk(chunk)
                if matches!(&chunk.content, ContentBlock::Text(text) if text.text == "probe reply")
        )
    });
    let saw_config = notifications.iter().any(|notification| {
        matches!(
            &notification.update,
            SessionUpdate::ConfigOptionUpdate(update) if update.config_options.len() == 2
        )
    });
    assert!(saw_text, "agent_message_chunk notification missing");
    assert!(saw_config, "config_option_update notification missing");

    let captured = state.captured_config.lock().unwrap();
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0]["configId"], "mode");
    assert_eq!(captured[1]["configId"], "yolo");
    assert_eq!(captured[1]["type"], "boolean");
    assert_eq!(captured[1]["value"], true);

    match state.permission_outcome.lock().unwrap().clone() {
        Some(RequestPermissionOutcome::Selected(selected)) => {
            assert_eq!(selected.option_id.0.as_ref(), "allow-once");
        }
        other => return Err(format!("unexpected permission outcome: {other:?}").into()),
    }

    println!(
        "roundtrip: initialize=1 session=sess-1 config_options=2 select_set=ok toggle_set=ok prompt=end_turn"
    );
    println!(
        "roundtrip: notifications=2 permission=selected(allow-once) cancel_notifications={}",
        *state.cancel_count.lock().unwrap()
    );
    Ok(())
}

fn main() {
    let result = check_type_roundtrips().and_then(|()| {
        run_in_memory_session().map_err(|error| -> Box<dyn Error> {
            std::io::Error::other(format!("in-memory session failed: {error}")).into()
        })
    });
    match result {
        Ok(()) => println!("agent-client-protocol 2.1.0 vendor probe passed"),
        Err(error) => {
            eprintln!("agent-client-protocol 2.1.0 vendor probe failed: {error}");
            std::process::exit(1);
        }
    }
}
