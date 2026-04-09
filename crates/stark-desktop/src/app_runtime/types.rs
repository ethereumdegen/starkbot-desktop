use stark_core::agent::orchestrator::OrchestratorEvent;

#[derive(Debug, Clone)]
pub enum AppMessage {
    Action(String),
    SetField(String, String),
    AgentResponse(OrchestratorEvent),
    OpenUrl(String),
}
