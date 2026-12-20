//! Page rendering for the Ripcord desktop app.
use eframe::egui::{self, Color32, RichText};
use ripcord::{
    config::{
        CredentialsStore, ModelEdit, PROVIDER_KINDS, ProviderConfig, RoleRoute, SecretValue,
    },
    connect::HostKind,
    control::{ActionPacing, ExecutionMode, SessionState},
    daemon::IpcRequest,
    window_capture,
};
use zeroize::Zeroize;

use crate::{
    app::{
        ACCENT, ConfirmAction, ConfirmDialog, ControlForm, GREEN, MUTED, Page, ProviderForm, RED,
        RipcordApp, TestState, UiForm, YELLOW, execution_mode_label, hud_anchor_label,
        hud_style_label, locale_label, optional_text, pacing_label, provider_credential_summary,
        save_control_and_apply, save_recording_and_apply, save_ui_and_apply, session_state_label,
        suggested_endpoint,
    },
    backend::{self},
};

fn role_label(role: &str) -> &'static str {
    match role {
        "speech" => "Fala / transcrição",
        "brain" => "Cérebro principal",
        "decide" => "Decisor de risco",
        "motor" => "Motor de ações",
        "verify" => "Verificação",
        _ => "Papel",
    }
}

fn role_description(role: &str) -> &'static str {
    match role {
        "speech" => "Voz e transcrição (STT/TTS ou live).",
        "brain" => "Modelo principal que decide os passos da tarefa.",
        "decide" => "Avalia risco antes de ações sensíveis (local ou remoto).",
        "motor" => "Grounding/ações (direct usa coordenadas do modelo).",
        "verify" => "Confere o resultado (os = verificação local).",
        _ => "",
    }
}

fn builtin_routes(role: &str) -> &'static [&'static str] {
    match role {
        "speech" => &["disabled", "passthrough"],
        "brain" => &["disabled"],
        "decide" => &["disabled", "local"],
        "motor" => &["direct"],
        "verify" => &["disabled", "os"],
        _ => &[],
    }
}

fn route_summary(route: &RoleRoute) -> String {
    match route {
        RoleRoute::Named(name) => name.clone(),
        RoleRoute::WithModel { provider, model } => format!("{provider} · modelo {model}"),
    }
}

fn provider_roles(config: &ripcord::config::AppConfig, name: &str) -> Vec<&'static str> {
    config
        .routing
        .iter()
        .filter(|(_, route)| route.provider() == name)
        .map(|(role, _)| role)
        .collect()
}

impl RipcordApp {
    // ---------------------------------------------------------------------
    // Overview
    // ---------------------------------------------------------------------
    pub fn page_overview(&mut self, ui: &mut egui::Ui) {
        ui.heading("Visão geral");
        ui.colored_label(
            MUTED,
            "Estado do daemon e da sessão, rota ativa e atalhos. O botão STOP fica sempre na barra superior.",
        );
        ui.add_space(6.0);

        let status = self.status.clone();
        let daemon_error = self.daemon_error.clone();
        let daemon_action_inflight = self.daemon_action_inflight;
        let binary_missing = backend::ripcord_binary().is_none();
        let mut start_daemon = false;
        let mut confirm_action: Option<ConfirmAction> = None;
        let mut ipc_action: Option<(&'static str, IpcRequest)> = None;
        let mut refresh_status = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Daemon").strong().color(ACCENT));
            ui.separator();
            if let Some(status) = &status {
                ui.horizontal(|ui| {
                    ui.colored_label(GREEN, "• Rodando");
                    if let Some(instance) = &status.instance {
                        ui.label(format!(
                            "PID {} · protocolo v{}",
                            instance.pid, instance.protocol_version
                        ));
                    }
                });
                ui.label(format!(
                    "IPC: {}",
                    ripcord::daemon::default_ipc_endpoint().display()
                ));
                ui.label(format!(
                    "Rota ativa: {}",
                    status.active_route.as_deref().unwrap_or("—")
                ));
                ui.horizontal(|ui| {
                    if ui.button("Parar daemon").clicked() {
                        confirm_action = Some(ConfirmAction::StopDaemon);
                    }
                    if ui.button("Atualizar status").clicked() {
                        refresh_status = true;
                    }
                });
            } else {
                ui.colored_label(MUTED, "• Parado");
                if let Some(error) = &daemon_error {
                    ui.colored_label(RED, format!("Erro de IPC: {error}"));
                }
                ui.label(
                    "O daemon é o único dono do desktop (DesktopClaim). Inicie-o para sessões, HUD, gravação e para o bridge MCP atendido por IPC.",
                );
                ui.horizontal(|ui| {
                    let label = if daemon_action_inflight {
                        "Iniciando..."
                    } else {
                        "Iniciar daemon"
                    };
                    if ui
                        .add_enabled(!daemon_action_inflight, egui::Button::new(label))
                        .clicked()
                    {
                        start_daemon = true;
                    }
                    if ui.button("Atualizar status").clicked() {
                        refresh_status = true;
                    }
                });
                if binary_missing {
                    ui.colored_label(YELLOW, backend::missing_binary_message());
                }
            }
        });
        ui.add_space(4.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Sessão atual").strong().color(ACCENT));
            ui.separator();
            if let Some(status) = &status {
                let session = &status.session;
                egui::Grid::new("overview_session_grid")
                    .num_columns(2)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Estado");
                        let color = match session.state {
                            SessionState::Paused | SessionState::Reviewing => YELLOW,
                            SessionState::Terminated => RED,
                            _ => GREEN,
                        };
                        ui.colored_label(color, session_state_label(session.state));
                        ui.end_row();
                        ui.label("Sessão");
                        ui.monospace(&session.session_id);
                        ui.end_row();
                        ui.label("Geração / cena / sequência");
                        ui.label(format!(
                            "{} / {} / {}",
                            session.generation_id, session.scene_revision, session.next_seq
                        ));
                        ui.end_row();
                        ui.label("Observação atual");
                        ui.label(
                            session
                                .observation_id
                                .map(|id| id.to_string())
                                .unwrap_or_else(|| "—".into()),
                        );
                        ui.end_row();
                        if let Some(review) = session.review_id {
                            ui.label("Revisão pendente");
                            ui.colored_label(YELLOW, format!("review #{review} (Confirm local)"));
                            ui.end_row();
                        }
                        ui.label("Dono do controle");
                        ui.label(
                            session
                                .grant_owner
                                .map(|owner| format!("{owner:?}"))
                                .unwrap_or_else(|| "—".into()),
                        );
                        ui.end_row();
                        ui.label("Gravação");
                        ui.label(format!("{:?}", status.recording.state));
                        ui.end_row();
                        ui.label("Watch");
                        ui.label(format!("{:?}", status.watch.state));
                        ui.end_row();
                    });
                if status.permission_pending {
                    ui.colored_label(YELLOW, "Há uma permissão de uplink aguardando decisão.");
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let paused = session.state == SessionState::Paused;
                    if paused {
                        if ui.button("Retomar").clicked() {
                            ipc_action = Some(("Retomar sessão", IpcRequest::Resume));
                        }
                    } else if ui.button("Pausar").clicked() {
                        ipc_action = Some(("Pausar sessão", IpcRequest::Pause));
                    }
                    if ui.button("Resetar sessão").clicked() {
                        confirm_action = Some(ConfirmAction::ResetSession);
                    }
                    if ui.button("Gravar tela").clicked() {
                        ipc_action = Some(("Iniciar gravação", IpcRequest::RecordStart));
                    }
                    if ui.button("Parar gravação").clicked() {
                        ipc_action = Some(("Parar gravação", IpcRequest::RecordStop));
                    }
                });
            } else {
                ui.colored_label(MUTED, "Nenhuma sessão ativa enquanto o daemon estiver parado.");
                ui.label("Dica: configure provedor/modelo e credencial nas páginas ao lado antes de iniciar uma tarefa.");
            }
        });
        ui.add_space(4.0);

        let routes: Vec<(&'static str, String, bool)> = self
            .config
            .routing
            .iter()
            .map(|(role, route)| {
                let is_disabled = route.provider() == "disabled";
                (role, route_summary(route), is_disabled)
            })
            .collect();
        let providers: Vec<(String, ProviderConfig)> = self
            .config
            .providers
            .iter()
            .map(|(name, provider)| (name.clone(), provider.clone()))
            .collect();
        let stored = self.stored_credentials.clone();
        let missing_credentials: Vec<String> = providers
            .iter()
            .filter_map(|(name, provider)| {
                let summary = provider_credential_summary(provider, &stored);
                summary.starts_with("faltando").then(|| format!("{name} ({summary})"))
            })
            .collect();
        let mut navigate: Option<Page> = None;
        let mut reload_config = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Rotas configuradas").strong().color(ACCENT));
            ui.separator();
            egui::Grid::new("overview_routes_grid")
                .num_columns(2)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    for (role, summary, _) in &routes {
                        ui.label(role_label(role));
                        ui.label(summary);
                        ui.end_row();
                    }
                });
            if routes.iter().any(|(role, _, disabled)| *role == "brain" && *disabled) {
                ui.colored_label(
                    YELLOW,
                    "Brain está desabilitado: configure um provedor e uma rota brain para usar sessões.",
                );
            }
            for warning in &missing_credentials {
                ui.colored_label(YELLOW, format!("Credencial ausente: {warning}"));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Configurar rotas").clicked() {
                    navigate = Some(Page::Models);
                }
                if ui.button("Gerenciar provedores").clicked() {
                    navigate = Some(Page::Providers);
                }
                if ui.button("Integrações (Codex/Vovy)").clicked() {
                    navigate = Some(Page::Integrations);
                }
                if ui.button("Diagnóstico").clicked() {
                    navigate = Some(Page::Doctor);
                }
                if ui.button("Config. TOML").clicked() {
                    navigate = Some(Page::Toml);
                }
                if ui.button("Recarregar config").clicked() {
                    reload_config = true;
                }
            });
        });

        if start_daemon {
            self.daemon_action_inflight = true;
            backend::spawn_daemon_start(self.tx.clone(), self.config_arg.clone());
        }
        if refresh_status {
            self.poll_status_now();
        }
        if let Some((label, request)) = ipc_action {
            self.send_ipc(label, request);
        }
        if let Some(action) = confirm_action {
            self.open_confirm(action);
        }
        if let Some(page) = navigate {
            self.page = page;
        }
        if reload_config {
            self.reload_config();
            self.notice_info("Configuração recarregada do disco.");
        }
    }

    pub fn open_confirm(&mut self, action: ConfirmAction) {
        let (title, message) = match &action {
            ConfirmAction::RemoveProvider(name) => (
                "Remover provedor",
                format!("Remover o provedor `{name}` do ripcord.toml? Esta ação cria backup automático e não altera outras seções."),
            ),
            ConfirmAction::RemoveCredential(name) => {
                let providers: Vec<String> = self
                    .config
                    .providers
                    .iter()
                    .filter(|(_, provider)| {
                        provider.credential_name.as_deref() == Some(name.as_str())
                            || provider.api_key_env.as_deref() == Some(name.as_str())
                    })
                    .map(|(provider, _)| provider.clone())
                    .collect();
                let message = if providers.is_empty() {
                    format!("Remover a credencial `{name}` do cofre local (arquivo env)?")
                } else {
                    format!(
                        "Remover a credencial `{name}`? Estes provedores a referenciam: {}. A remoção não apaga variáveis de ambiente do sistema.",
                        providers.join(", ")
                    )
                };
                ("Remover credencial", message)
            }
            ConfirmAction::ForgetMemory(index) => (
                "Esquecer memória",
                format!("Remover permanentemente a entrada #{} da memória do perfil?", index + 1),
            ),
            ConfirmAction::StopDaemon => (
                "Parar daemon",
                "Parar o daemon encerra a sessão ativa e libera o DesktopClaim. Continuar?".into(),
            ),
            ConfirmAction::ResetSession => (
                "Resetar sessão",
                "Resetar encerra a sessão atual e inicia uma nova com outro session_id. Continuar?".into(),
            ),
            ConfirmAction::RestoreControlDefaults => (
                "Restaurar padrões",
                "Carregar os padrões seguros no formulário de controle? Nada é salvo até você clicar em Salvar.".into(),
            ),
            ConfirmAction::RevokeAllWindows => (
                "Revogar autorizações de janela",
                "Revogar todas as autorizações de captura de janela? O MCP em modo observação passará a recusar qualquer captura até você autorizar novamente.".into(),
            ),
        };
        self.confirm = Some(ConfirmDialog {
            title: title.into(),
            message,
            action,
        });
    }

    // ---------------------------------------------------------------------
    // Providers
    // ---------------------------------------------------------------------
    fn start_provider_test(&mut self, name: String) {
        if self.config_error.is_some() {
            self.notice_error("Corrija a configuração antes de testar um provedor.");
            return;
        }
        self.provider_tests.insert(name.clone(), TestState::Running);
        backend::spawn_provider_test(self.tx.clone(), self.config_path.clone(), name);
    }

    fn start_discover(&mut self, name: String) {
        if self.config_error.is_some() {
            self.notice_error("Corrija a configuração antes de buscar modelos.");
            return;
        }
        let Some(provider) = self.config.providers.get(&name).cloned() else {
            self.notice_error(format!("Salve o provedor `{name}` antes de buscar modelos."));
            return;
        };
        if !self.discover_running.insert(name.clone()) {
            return;
        }
        backend::spawn_discover(
            self.tx.clone(),
            name,
            provider,
            backend::env_file_path(),
        );
    }

    pub fn page_providers(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Provedores");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Recarregar config").clicked() {
                    self.reload_config();
                    self.notice_info("Configuração recarregada.");
                }
                if ui.button("Adicionar provedor").clicked() {
                    self.provider_form = Some(ProviderForm::new());
                }
            });
        });
        ui.colored_label(
            MUTED,
            "Edições usam a mesma validação e persistência atômica da CLI, preservando comentários e outras seções.",
        );
        ui.add_space(6.0);

        // Add/Edit form
        if self.provider_form.is_some() {
            let mut form_action: Option<FormAction> = None;
            if let Some(form) = self.provider_form.as_mut() {
                let title = match &form.original {
                    Some(original) => format!("Editar provedor `{original}`"),
                    None => "Novo provedor".into(),
                };
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title).strong().color(ACCENT));
                    ui.separator();
                    egui::Grid::new("provider_form_grid")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Nome");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.name)
                                    .desired_width(320.0)
                                    .hint_text("ex.: deepseek, ollama_local"),
                            );
                            ui.end_row();

                            ui.label("Tipo (kind)");
                            let old_kind = form.kind.clone();
                            egui::ComboBox::from_id_salt("provider_kind_combo")
                                .selected_text(if form.kind.is_empty() {
                                    "(escolher)"
                                } else {
                                    form.kind.as_str()
                                })
                                .width(300.0)
                                .show_ui(ui, |ui| {
                                    for kind in PROVIDER_KINDS {
                                        ui.selectable_value(
                                            &mut form.kind,
                                            kind.to_owned(),
                                            kind,
                                        );
                                    }
                                    if !PROVIDER_KINDS.contains(&form.kind.as_str())
                                        && !form.kind.is_empty()
                                    {
                                        ui.selectable_value(
                                            &mut form.kind,
                                            old_kind.clone(),
                                            old_kind.as_str(),
                                        );
                                    }
                                });
                            if form.kind != old_kind {
                                let old_default = suggested_endpoint(&old_kind);
                                if form.endpoint.trim().is_empty()
                                    || (!old_default.is_empty()
                                        && form.endpoint.trim() == old_default)
                                {
                                    form.endpoint = suggested_endpoint(&form.kind).to_owned();
                                }
                            }
                            ui.end_row();

                            ui.label("Endpoint");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut form.endpoint)
                                        .desired_width(320.0)
                                        .hint_text("ex.: https://api.openai.com/v1 ou http://127.0.0.1:11434"),
                                );
                                let suggested = suggested_endpoint(&form.kind);
                                if !suggested.is_empty()
                                    && ui.small_button("Usar padrão").clicked()
                                {
                                    form.endpoint = suggested.to_owned();
                                }
                            });
                            ui.end_row();

                            ui.label("Modelo");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.model)
                                    .desired_width(320.0)
                                    .hint_text("ID do modelo (ex.: deepseek-chat); obrigatório nos genéricos"),
                            );
                            ui.end_row();

                            ui.label("Variável de ambiente");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.api_key_env)
                                    .desired_width(320.0)
                                    .hint_text("ex.: OPENAI_API_KEY (api_key_env)"),
                            );
                            ui.end_row();

                            ui.label("Credencial no cofre");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.credential_name)
                                    .desired_width(320.0)
                                    .hint_text("nome salvo na página Credenciais (credential_name)"),
                            );
                            ui.end_row();
                        });

                    egui::CollapsingHeader::new("Avançado (opcional)")
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Grid::new("provider_advanced_grid")
                                .num_columns(2)
                                .spacing([14.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("Protocolo");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.protocol)
                                            .desired_width(300.0)
                                            .hint_text("vazio = padrão do kind (ex.: openai-chat, anthropic-messages)"),
                                    );
                                    ui.end_row();
                                    ui.label("Thinking");
                                    egui::ComboBox::from_id_salt("provider_thinking_combo")
                                        .selected_text(match form.thinking {
                                            None => "Padrão",
                                            Some(true) => "Ligado",
                                            Some(false) => "Desligado",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut form.thinking,
                                                None,
                                                "Padrão",
                                            );
                                            ui.selectable_value(
                                                &mut form.thinking,
                                                Some(true),
                                                "Ligado",
                                            );
                                            ui.selectable_value(
                                                &mut form.thinking,
                                                Some(false),
                                                "Desligado",
                                            );
                                        });
                                    ui.end_row();
                                    ui.label("Reasoning effort");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.reasoning_effort)
                                            .desired_width(300.0)
                                            .hint_text("ex.: low, medium, high"),
                                    );
                                    ui.end_row();
                                    ui.label("Timeout (s)");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.timeout_secs)
                                            .desired_width(120.0)
                                            .hint_text("vazio = padrão"),
                                    );
                                    ui.end_row();
                                    ui.label("Vision max edge");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.vision_max_edge)
                                            .desired_width(120.0)
                                            .hint_text("px"),
                                    );
                                    ui.end_row();
                                    ui.label("Vision detail");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.vision_detail)
                                            .desired_width(300.0)
                                            .hint_text("ex.: high, low, auto"),
                                    );
                                    ui.end_row();
                                });
                        });
                    ui.add_space(4.0);
                    ui.colored_label(
                        MUTED,
                        "api_key_env lê uma variável do sistema; credential_name lê do cofre local. Nunca cole chaves literais aqui.",
                    );
                    if let Some(error) = &form.error {
                        ui.colored_label(RED, error);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Salvar").clicked() {
                            form_action = Some(FormAction::Save);
                        }
                        if let Some(original) = form.original.clone() {
                            let running = self.provider_tests.get(&original).is_some_and(
                                |state| matches!(state, TestState::Running),
                            );
                            if ui
                                .add_enabled(!running, egui::Button::new("Testar conexão"))
                                .clicked()
                            {
                                form_action = Some(FormAction::Test(original.clone()));
                            }
                            let discovering = self.discover_running.contains(&original);
                            if ui
                                .add_enabled(!discovering, egui::Button::new("Buscar modelos"))
                                .clicked()
                            {
                                form_action = Some(FormAction::Discover(original));
                            }
                        }
                        if ui.button("Cancelar").clicked() {
                            form_action = Some(FormAction::Cancel);
                        }
                    });
                });
            }
            ui.add_space(6.0);
            match form_action {
                Some(FormAction::Save) => self.save_provider_form(),
                Some(FormAction::Cancel) => self.provider_form = None,
                Some(FormAction::Test(name)) => self.start_provider_test(name),
                Some(FormAction::Discover(name)) => self.start_discover(name),
                None => {}
            }
        }

        let search_changed = ui
            .horizontal(|ui| {
                ui.label("Buscar:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.provider_search)
                        .desired_width(260.0)
                        .hint_text("nome, kind, endpoint ou modelo"),
                );
                ui.small("A configuração alterada vale na próxima sessão/turno.");
            })
            .response
            .changed();
        let _ = search_changed;
        ui.add_space(4.0);

        let filter = self.provider_search.trim().to_lowercase();
        let providers: Vec<(String, ProviderConfig)> = self
            .config
            .providers
            .iter()
            .map(|(name, provider)| (name.clone(), provider.clone()))
            .collect();
        if providers.is_empty() {
            ui.colored_label(
                MUTED,
                "Nenhum provedor configurado ainda. Clique em “Adicionar provedor” para começar.",
            );
            return;
        }
        let stored = self.stored_credentials.clone();
        let config = self.config.clone();
        let mut action: Option<ProvAction> = None;
        for (name, provider) in providers {
            if !filter.is_empty() {
                let haystack = format!(
                    "{name} {} {} {}",
                    provider.kind,
                    provider.endpoint.as_deref().unwrap_or(""),
                    provider.model.as_deref().unwrap_or("")
                )
                .to_lowercase();
                if !haystack.contains(&filter) {
                    continue;
                }
            }
            let roles = provider_roles(&config, &name);
            let credential = provider_credential_summary(&provider, &stored);
            let test_state = self.provider_tests.get(&name).cloned();
            let discover_count = self.discovered_models.get(&name).map(Vec::len);
            let discover_error = self.discover_errors.get(&name).cloned();
            let discovering = self.discover_running.contains(&name);
            let name_for_ui = name.clone();
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&name_for_ui).strong().size(15.0));
                    ui.colored_label(ACCENT, &provider.kind);
                    if roles.is_empty() {
                        ui.colored_label(MUTED, "não usado em rotas");
                    } else {
                        let roles_text: Vec<String> = roles
                            .iter()
                            .map(|role| role_label(role).to_owned())
                            .collect();
                        ui.label(format!("papéis: {}", roles_text.join(", ")));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MUTED, "Endpoint:");
                    ui.monospace(provider.endpoint.as_deref().unwrap_or("(padrão do kind)"));
                    ui.separator();
                    ui.colored_label(MUTED, "Modelo:");
                    ui.monospace(
                        provider
                            .model
                            .as_deref()
                            .unwrap_or("(padrão do adapter / por papel)"),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MUTED, "Credencial:");
                    let color = if credential.starts_with("faltando") {
                        YELLOW
                    } else if credential.starts_with("sem chave") {
                        MUTED
                    } else {
                        GREEN
                    };
                    ui.colored_label(color, &credential);
                    if let Some(count) = discover_count {
                        ui.separator();
                        ui.colored_label(GREEN, format!("{count} modelo(s) descobertos"));
                    }
                    if discovering {
                        ui.separator();
                        ui.colored_label(YELLOW, "buscando modelos...");
                    }
                });
                if let Some(error) = &discover_error {
                    ui.colored_label(RED, format!("Busca de modelos: {error}"));
                }
                match test_state {
                    Some(TestState::Running) => {
                        ui.colored_label(YELLOW, "Testando conexão...");
                    }
                    Some(TestState::Done(Ok(probe))) => {
                        let color = match probe.status {
                            ripcord::config::ProbeStatus::Ok => GREEN,
                            ripcord::config::ProbeStatus::AuthRequired => YELLOW,
                            ripcord::config::ProbeStatus::Failed => RED,
                        };
                        let latency = probe
                            .latency_ms
                            .map(|ms| format!("{ms} ms"))
                            .unwrap_or_else(|| "—".into());
                        let http = probe
                            .http_status
                            .map(|code| format!("HTTP {code}"))
                            .unwrap_or_default();
                        ui.colored_label(
                            color,
                            format!("Teste: {:?} · {:?} · {} · {:?}", probe.status, probe.stage, http, latency),
                        );
                    }
                    Some(TestState::Done(Err(error))) => {
                        ui.colored_label(RED, format!("Teste falhou: {error}"));
                    }
                    None => {}
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Editar").clicked() {
                        action = Some(ProvAction::Edit(name_for_ui.clone(), provider.clone()));
                    }
                    if ui.button("Duplicar").clicked() {
                        action = Some(ProvAction::Duplicate(name_for_ui.clone(), provider.clone()));
                    }
                    let testing = self
                        .provider_tests
                        .get(&name_for_ui)
                        .is_some_and(|state| matches!(state, TestState::Running));
                    if ui
                        .add_enabled(!testing, egui::Button::new("Testar"))
                        .clicked()
                    {
                        action = Some(ProvAction::Test(name_for_ui.clone()));
                    }
                    if ui
                        .add_enabled(!discovering, egui::Button::new("Buscar modelos"))
                        .clicked()
                    {
                        action = Some(ProvAction::Discover(name_for_ui.clone()));
                    }
                    if ui.button("Remover").clicked() {
                        action = Some(ProvAction::Remove(name_for_ui.clone()));
                    }
                });
            });
            ui.add_space(4.0);
        }

        match action {
            Some(ProvAction::Edit(name, provider)) => {
                self.provider_form = Some(ProviderForm::from_existing(&name, &provider));
            }
            Some(ProvAction::Duplicate(name, provider)) => {
                let mut form = ProviderForm::from_existing(&name, &provider);
                form.original = None;
                form.name = format!("{name}_copy");
                self.provider_form = Some(form);
            }
            Some(ProvAction::Test(name)) => self.start_provider_test(name),
            Some(ProvAction::Discover(name)) => self.start_discover(name),
            Some(ProvAction::Remove(name)) => {
                let bound = provider_roles(&self.config, &name);
                if !bound.is_empty() {
                    let roles: Vec<&str> = bound.iter().map(|role| role_label(role)).collect();
                    self.notice_error(format!(
                        "O provedor `{name}` está em uso nas rotas: {}. Altere essas rotas antes de removê-lo.",
                        roles.join(", ")
                    ));
                } else {
                    self.open_confirm(ConfirmAction::RemoveProvider(name));
                }
            }
            None => {}
        }
    }

    fn save_provider_form(&mut self) {
        let Some(form) = self.provider_form.as_ref() else {
            return;
        };
        let (name, provider) = match form.build() {
            Ok(built) => built,
            Err(error) => {
                if let Some(form) = self.provider_form.as_mut() {
                    form.error = Some(error);
                }
                return;
            }
        };
        let edit = match &form.original {
            Some(original) => ModelEdit::Edit {
                original: original.clone(),
                name,
                provider,
            },
            None => ModelEdit::Add { name, provider },
        };
        match ripcord::config::persist::save_model_edit(&self.config_path, edit) {
            Ok(saved) => {
                self.apply_saved_config(saved);
                self.provider_form = None;
                self.notice_success("Provedor salvo no ripcord.toml.");
            }
            Err(error) => {
                if let Some(form) = self.provider_form.as_mut() {
                    form.error = Some(error.to_string());
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Models & routing
    // ---------------------------------------------------------------------
    pub fn page_models(&mut self, ui: &mut egui::Ui) {
        ui.heading("Modelos & Rotas");
        ui.colored_label(
            MUTED,
            "Cada papel usa uma rota nativa (disabled/local/direct/os), um provedor ou provedor + modelo específico. Alterações são salvas no ripcord.toml e valem na próxima sessão/turno.",
        );
        ui.add_space(6.0);

        let providers: Vec<(String, ProviderConfig)> = self
            .config
            .providers
            .iter()
            .map(|(name, provider)| (name.clone(), provider.clone()))
            .collect();
        let provider_names: Vec<String> = providers.iter().map(|(name, _)| name.clone()).collect();
        let discovered = self.discovered_models.clone();
        let discover_errors = self.discover_errors.clone();
        let discover_running = self.discover_running.clone();
        let tests = self.provider_tests.clone();
        let brain_disabled = self.config.routing.brain.provider() == "disabled";

        if brain_disabled {
            ui.colored_label(
                YELLOW,
                "Brain desabilitado: escolha um provedor para o papel brain (ou use um provedor local tipo Ollama).",
            );
        }
        if providers.is_empty() {
            ui.colored_label(MUTED, "Nenhum provedor cadastrado — adicione um na página Provedores.");
        }
        ui.add_space(4.0);

        let mut drafts = std::mem::take(&mut self.route_drafts);
        let mut route_action: Option<RouteAction> = None;
        for draft in drafts.iter_mut() {
            let role = draft.role;
            let role_name = role_label(role);
            let options = {
                let mut options: Vec<String> = builtin_routes(role)
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect();
                for name in &provider_names {
                    if !options.contains(name) {
                        options.push(name.clone());
                    }
                }
                if !options.contains(&draft.provider) {
                    options.push(draft.provider.clone());
                }
                options
            };
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(role_name).strong().size(15.0));
                    ui.colored_label(MUTED, format!("({role})"));
                    ui.small(role_description(role));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Rota:");
                    egui::ComboBox::from_id_salt(("route_provider", role))
                        .selected_text(if draft.provider.is_empty() {
                            "(escolher)"
                        } else {
                            draft.provider.as_str()
                        })
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for option in &options {
                                let label = if builtin_routes(role).contains(&option.as_str()) {
                                    format!("nativo: {option}")
                                } else {
                                    option.clone()
                                };
                                ui.selectable_value(&mut draft.provider, option.clone(), label);
                            }
                        });
                    ui.label("Modelo (override):");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.model)
                            .desired_width(240.0)
                            .hint_text("vazio = modelo do provedor"),
                    );
                });
                if let Some(models) = discovered.get(&draft.provider)
                    && !models.is_empty()
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Modelos descobertos:");
                        egui::ComboBox::from_id_salt(("route_discovered", role))
                            .selected_text(if draft.model.is_empty() {
                                "(usar modelo do provedor)"
                            } else {
                                draft.model.as_str()
                            })
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut draft.model,
                                    String::new(),
                                    "(usar modelo do provedor)",
                                );
                                for model in models {
                                    ui.selectable_value(
                                        &mut draft.model,
                                        model.id.clone(),
                                        &model.id,
                                    );
                                }
                            });
                    });
                }
                let provider_configured = self
                    .config
                    .providers
                    .get(&draft.provider)
                    .cloned();
                let builtin = builtin_routes(role).contains(&draft.provider.as_str());
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Aplicar rota").clicked() {
                        route_action = Some(RouteAction::Apply {
                            role,
                            provider: draft.provider.clone(),
                            model: draft.model.clone(),
                        });
                    }
                    if !builtin && provider_configured.is_some() {
                        let running = tests
                            .get(&draft.provider)
                            .is_some_and(|state| matches!(state, TestState::Running));
                        if ui
                            .add_enabled(!running, egui::Button::new("Testar provedor"))
                            .clicked()
                        {
                            route_action = Some(RouteAction::Test(draft.provider.clone()));
                        }
                        let discovering = discover_running.contains(&draft.provider);
                        if ui
                            .add_enabled(!discovering, egui::Button::new("Buscar modelos"))
                            .clicked()
                        {
                            route_action = Some(RouteAction::Discover(draft.provider.clone()));
                        }
                        if discovering {
                            ui.colored_label(YELLOW, "buscando...");
                        }
                    }
                    if let Some(TestState::Done(Ok(probe))) = tests.get(&draft.provider) {
                        let color = match probe.status {
                            ripcord::config::ProbeStatus::Ok => GREEN,
                            ripcord::config::ProbeStatus::AuthRequired => YELLOW,
                            ripcord::config::ProbeStatus::Failed => RED,
                        };
                        ui.colored_label(
                            color,
                            format!(
                                "teste: {:?}{}",
                                probe.status,
                                probe
                                    .latency_ms
                                    .map(|ms| format!(" · {ms} ms"))
                                    .unwrap_or_default()
                            ),
                        );
                    }
                });
                if let Some(error) = discover_errors.get(&draft.provider) {
                    ui.colored_label(RED, format!("Buscar modelos: {error}"));
                }
                if let Some(error) = &draft.error {
                    ui.colored_label(RED, error);
                }
            });
            ui.add_space(4.0);
        }
        self.route_drafts = drafts;

        ui.colored_label(
            MUTED,
            "Dica: use “Buscar modelos” no provedor (ou na página Provedores) para listar IDs do endpoint; o campo de override aceita qualquer ID manualmente.",
        );
        ui.add_space(4.0);
        if ui.button("Recarregar rotas do arquivo").clicked() {
            self.reload_config();
            self.notice_info("Rotas recarregadas do arquivo.");
        }

        match route_action {
            Some(RouteAction::Apply {
                role,
                provider,
                model,
            }) => {
                let route = match optional_text(&model) {
                    Some(model) => RoleRoute::WithModel { provider, model },
                    None => RoleRoute::Named(provider),
                };
                match ripcord::config::persist::save_model_edit(
                    &self.config_path,
                    ModelEdit::Bind {
                        role: role.to_owned(),
                        route,
                    },
                ) {
                    Ok(saved) => {
                        self.apply_saved_config(saved);
                        self.notice_success(format!(
                            "Rota `{role}` salva; aplica na próxima sessão/turno."
                        ));
                    }
                    Err(error) => {
                        if let Some(draft) = self
                            .route_drafts
                            .iter_mut()
                            .find(|draft| draft.role == role)
                        {
                            draft.error = Some(error.to_string());
                        }
                        self.notice_error(format!("Rota `{role}`: {error}"));
                    }
                }
            }
            Some(RouteAction::Test(name)) => self.start_provider_test(name),
            Some(RouteAction::Discover(name)) => self.start_discover(name),
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Credentials
    // ---------------------------------------------------------------------
    pub fn page_credentials(&mut self, ui: &mut egui::Ui) {
        ui.heading("Credenciais");
        ui.colored_label(
            MUTED,
            "Segredos ficam no cofre local (~/.config/ripcord/env, privado do usuário) e nunca são exibidos depois de salvos. A UI grava em processo, sem IPC, argv ou logs.",
        );
        ui.add_space(6.0);

        let stored = self.stored_credentials.clone();
        let providers: Vec<(String, ProviderConfig)> = self
            .config
            .providers
            .iter()
            .map(|(name, provider)| (name.clone(), provider.clone()))
            .collect();
        let mut action: Option<CredAction> = None;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Cofre local").strong().color(ACCENT));
            ui.separator();
            if stored.is_empty() {
                ui.colored_label(MUTED, "Nenhuma credencial armazenada no cofre local.");
            } else {
                for name in &stored {
                    let users: Vec<String> = providers
                        .iter()
                        .filter(|(_, provider)| {
                            provider.credential_name.as_deref() == Some(name.as_str())
                                || provider.api_key_env.as_deref() == Some(name.as_str())
                        })
                        .map(|(provider, _)| provider.clone())
                        .collect();
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(name);
                        ui.colored_label(GREEN, "armazenada");
                        if users.is_empty() {
                            ui.colored_label(MUTED, "sem provedor referenciando");
                        } else {
                            ui.label(format!("usada por: {}", users.join(", ")));
                        }
                        if ui.button("Remover").clicked() {
                            action = Some(CredAction::Remove(name.clone()));
                        }
                    });
                }
            }
        });
        ui.add_space(4.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Adicionar ou atualizar credencial").strong().color(ACCENT));
            ui.separator();
            egui::Grid::new("credential_form_grid")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Nome");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cred_name)
                            .desired_width(260.0)
                            .hint_text("ex.: openai_work, deepseek"),
                    );
                    ui.end_row();
                    ui.label("Valor");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cred_value)
                            .password(true)
                            .desired_width(360.0)
                            .hint_text("cole a chave (mascarada)"),
                    );
                    ui.end_row();
                    ui.label("Confirmar valor");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cred_confirm)
                            .password(true)
                            .desired_width(360.0)
                            .hint_text("repita a chave"),
                    );
                    ui.end_row();
                });
            if let Some(error) = &self.cred_error {
                ui.colored_label(RED, error);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Salvar credencial").clicked() {
                    action = Some(CredAction::Save);
                }
                if ui.button("Limpar campos").clicked() {
                    action = Some(CredAction::Clear);
                }
            });
            ui.small("O valor é gravado diretamente via EnvFileStore; para variáveis do sistema, use api_key_env no provedor.");
        });
        ui.add_space(4.0);

        if !providers.is_empty() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Credenciais exigidas pelos provedores").strong().color(ACCENT));
                ui.separator();
                egui::Grid::new("credential_refs_grid")
                    .num_columns(3)
                    .striped(true)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Provedor");
                        ui.strong("Referência");
                        ui.strong("Situação");
                        ui.end_row();
                        for (name, provider) in &providers {
                            let reference = provider
                                .credential_name
                                .clone()
                                .or_else(|| provider.api_key_env.clone())
                                .or_else(|| {
                                    provider
                                        .profile()
                                        .credential_env()
                                        .map(str::to_owned)
                                })
                                .unwrap_or_else(|| "—".into());
                            let summary = provider_credential_summary(provider, &stored);
                            let color = if summary.starts_with("faltando") {
                                YELLOW
                            } else if summary.starts_with("sem chave") {
                                MUTED
                            } else {
                                GREEN
                            };
                            ui.label(name);
                            ui.monospace(reference);
                            ui.colored_label(color, summary);
                            ui.end_row();
                        }
                    });
            });
        }

        match action {
            Some(CredAction::Clear) => {
                self.cred_name.clear();
                self.cred_value.zeroize();
                self.cred_confirm.zeroize();
                self.cred_error = None;
            }
            Some(CredAction::Save) => self.save_credential(),
            Some(CredAction::Remove(name)) => {
                self.open_confirm(ConfirmAction::RemoveCredential(name));
            }
            None => {}
        }
    }

    fn save_credential(&mut self) {
        let name = self.cred_name.trim().to_owned();
        if name.is_empty() {
            self.cred_error = Some("Informe um nome para a credencial.".into());
            return;
        }
        if self.cred_value.is_empty() {
            self.cred_error = Some("Informe um valor para a credencial.".into());
            return;
        }
        if self.cred_value != self.cred_confirm {
            self.cred_error = Some("Os valores digitados não coincidem.".into());
            return;
        }
        match self
            .env_store
            .store(&name, &SecretValue::new(self.cred_value.trim()))
        {
            Ok(()) => {
                self.cred_name.clear();
                self.cred_value.zeroize();
                self.cred_confirm.zeroize();
                self.cred_error = None;
                self.stored_credentials = self.env_store.names().unwrap_or_default();
                self.notice_success(format!("Credencial `{name}` salva no cofre local."));
            }
            Err(error) => {
                self.cred_error = Some(error.to_string());
            }
        }
    }

    // ---------------------------------------------------------------------
    // Control
    // ---------------------------------------------------------------------
    pub fn page_control(&mut self, ui: &mut egui::Ui) {
        ui.heading("Controle & Segurança");
        ui.colored_label(
            MUTED,
            "O gate Confirm é sempre local (HUD): nenhum MCP, Vovy ou outro cliente consegue aprovar uma ação de risco. O modo e o pacing aplicam ao daemon ativo; os demais campos valem na próxima sessão/início.",
        );
        ui.add_space(6.0);

        let mut action: Option<ControlAction> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Modo de execução").strong().color(ACCENT));
            ui.separator();
            for (mode, description) in [
                (
                    ExecutionMode::Standard,
                    "Executa direto; ações de risco ainda pausam para Confirm local.",
                ),
                (
                    ExecutionMode::StepConfirm,
                    "Pede confirmação local antes de cada ação.",
                ),
                (
                    ExecutionMode::DryRun,
                    "Só planeja; não injeta input no desktop.",
                ),
                (
                    ExecutionMode::Guide,
                    "Orienta com anotações no HUD; input do desktop bloqueado.",
                ),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut self.control_form.mode, mode, execution_mode_label(mode));
                    ui.colored_label(MUTED, description);
                });
            }
            ui.add_space(4.0);
            ui.label("Pacing");
            ui.horizontal_wrapped(|ui| {
                for (pacing, description) in [
                    (ActionPacing::Calm, "mais lento e deliberado"),
                    (ActionPacing::Standard, "equilibrado"),
                    (ActionPacing::Fast, "mais rápido"),
                ] {
                    ui.radio_value(&mut self.control_form.pacing, pacing, pacing_label(pacing))
                        .on_hover_text(description);
                }
            });
            ui.checkbox(
                &mut self.control_form.action_block_enabled,
                "Bloquear ações destrutivas (proteção adicional)",
            );
        });
        ui.add_space(4.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Voz, wake words e tempos").strong().color(ACCENT));
            ui.separator();
            ui.checkbox(&mut self.control_form.wake_enabled, "Ativar wake words");
            ui.horizontal(|ui| {
                ui.label("Wake words (separadas por vírgula)");
                ui.add(
                    egui::TextEdit::singleline(&mut self.control_form.wake_words)
                        .desired_width(360.0)
                        .hint_text("ex.: ei ripcord, ripcord"),
                );
            });
            ui.colored_label(
                MUTED,
                "early_asr_ms deve ser menor ou igual a min_silence_ms; min_speech_ms deve ser maior que zero.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("early_asr_ms");
                ui.add(egui::DragValue::new(&mut self.control_form.early_asr_ms).range(0..=60_000));
                ui.separator();
                ui.label("min_silence_ms");
                ui.add(
                    egui::DragValue::new(&mut self.control_form.min_silence_ms).range(1..=120_000),
                );
                ui.separator();
                ui.label("min_speech_ms");
                ui.add(
                    egui::DragValue::new(&mut self.control_form.min_speech_ms).range(1..=60_000),
                );
            });
        });
        ui.add_space(4.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Limites e monitor").strong().color(ACCENT));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut self.control_form.budget_enabled,
                    "Limitar orçamento por sessão (US$)",
                );
                ui.add_enabled(
                    self.control_form.budget_enabled,
                    egui::DragValue::new(&mut self.control_form.budget_usd)
                        .range(0.0..=10_000.0)
                        .speed(0.05)
                        .fixed_decimals(2)
                        .prefix("US$ "),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut self.control_form.model_timeout_enabled,
                    "Timeout de modelo (s)",
                );
                ui.add_enabled(
                    self.control_form.model_timeout_enabled,
                    egui::DragValue::new(&mut self.control_form.model_timeout_secs)
                        .range(1..=3600),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Monitor (monitor_id)");
                ui.add(
                    egui::TextEdit::singleline(&mut self.control_form.monitor_id)
                        .desired_width(260.0)
                        .hint_text("vazio = monitor principal"),
                );
            });
            ui.colored_label(
                MUTED,
                "verify_roi, speech_eot e x11_repeat_key_gap_ms continuam preservados; edite em Config. TOML se precisar.",
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Salvar configurações").clicked() {
                action = Some(ControlAction::Save);
            }
            if ui.button("Recarregar do arquivo").clicked() {
                action = Some(ControlAction::Reload);
            }
            if ui.button("Restaurar padrões seguros").clicked() {
                action = Some(ControlAction::RestoreDefaults);
            }
        });
        match action {
            Some(ControlAction::Save) => save_control_and_apply(self),
            Some(ControlAction::Reload) => {
                self.reload_config();
                self.control_form = ControlForm::from_settings(&self.config.control);
                self.notice_info("Formulário de controle recarregado do arquivo.");
            }
            Some(ControlAction::RestoreDefaults) => {
                self.open_confirm(ConfirmAction::RestoreControlDefaults);
            }
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Voice & HUD
    // ---------------------------------------------------------------------
    pub fn page_voice_hud(&mut self, ui: &mut egui::Ui) {
        ui.heading("Voz, HUD & Aparência");
        ui.colored_label(
            MUTED,
            "Escolha idioma da interface, estilo/âncora/escala do HUD e skin. A prévia abaixo é ilustrativa; o HUD real aparece no desktop quando o daemon/overlay está ativo.",
        );
        ui.add_space(6.0);

        let mut action: Option<UiAction> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Aparência").strong().color(ACCENT));
            ui.separator();
            egui::Grid::new("ui_form_grid")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Idioma da UI");
                    egui::ComboBox::from_id_salt("ui_locale_combo")
                        .selected_text(
                            self.ui_form
                                .locale
                                .as_deref()
                                .map(locale_label)
                                .unwrap_or("Automático (sistema)"),
                        )
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.ui_form.locale,
                                None,
                                "Automático (sistema)",
                            );
                            for tag in ["en", "zh-CN", "ja", "ko", "es", "pt-BR", "ru"] {
                                ui.selectable_value(
                                    &mut self.ui_form.locale,
                                    Some(tag.to_owned()),
                                    format!("{} ({tag})", locale_label(tag)),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Estilo do HUD");
                    egui::ComboBox::from_id_salt("ui_hud_style_combo")
                        .selected_text(hud_style_label(self.ui_form.hud_style))
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for style in [
                                ripcord::config::HudStyle::Companion,
                                ripcord::config::HudStyle::Pill,
                                ripcord::config::HudStyle::TrayOnly,
                            ] {
                                ui.selectable_value(
                                    &mut self.ui_form.hud_style,
                                    style,
                                    hud_style_label(style),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Âncora do HUD");
                    egui::ComboBox::from_id_salt("ui_hud_anchor_combo")
                        .selected_text(hud_anchor_label(self.ui_form.hud_anchor))
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for anchor in [
                                ripcord::config::HudAnchor::TopLeft,
                                ripcord::config::HudAnchor::TopRight,
                                ripcord::config::HudAnchor::MiddleLeft,
                                ripcord::config::HudAnchor::MiddleRight,
                                ripcord::config::HudAnchor::BottomLeft,
                                ripcord::config::HudAnchor::BottomRight,
                            ] {
                                ui.selectable_value(
                                    &mut self.ui_form.hud_anchor,
                                    anchor,
                                    hud_anchor_label(anchor),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Escala do HUD");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.ui_form.hud_scale_enabled, "Manual");
                        ui.add_enabled(
                            self.ui_form.hud_scale_enabled,
                            egui::Slider::new(&mut self.ui_form.hud_scale, 0.5..=3.0)
                                .fixed_decimals(2),
                        );
                    });
                    ui.end_row();

                    ui.label("Skin");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ui_form.skin)
                            .desired_width(180.0)
                            .hint_text("default"),
                    );
                    ui.end_row();
                });
            ui.checkbox(
                &mut self.ui_form.motion_trail,
                "Rastro de movimento (motion trail) no HUD",
            );
            ui.add_space(4.0);
            draw_hud_preview(ui, &self.ui_form);
        });
        ui.add_space(4.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Gravação de tela").strong().color(ACCENT));
            ui.separator();
            egui::Grid::new("recording_form_grid")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Pasta de saída");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.recording_form.output_dir)
                            .desired_width(420.0)
                            .hint_text("vazio = ~/.config/ripcord/recordings"),
                    );
                    ui.end_row();
                    ui.label("Incluir HUD");
                    ui.checkbox(&mut self.recording_form.include_hud, "Gravar o overlay do Ripcord");
                    ui.end_row();
                    ui.label("Limite em disco");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.recording_form.max_disk_enabled, "Ativo");
                        ui.add_enabled(
                            self.recording_form.max_disk_enabled,
                            egui::DragValue::new(&mut self.recording_form.max_disk_mb)
                                .range(1..=1_000_000)
                                .suffix(" MB"),
                        );
                    });
                    ui.end_row();
                });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Salvar aparência").clicked() {
                action = Some(UiAction::SaveUi);
            }
            if ui.button("Salvar gravação").clicked() {
                action = Some(UiAction::SaveRecording);
            }
            if ui.button("Recarregar do arquivo").clicked() {
                action = Some(UiAction::Reload);
            }
        });
        match action {
            Some(UiAction::SaveUi) => save_ui_and_apply(self),
            Some(UiAction::SaveRecording) => save_recording_and_apply(self),
            Some(UiAction::Reload) => {
                self.reload_config();
                self.ui_form = UiForm::from_settings(&self.config.ui);
                self.recording_form =
                    crate::app::RecordingForm::from_settings(&self.config.recording);
                self.notice_info("Aparência recarregada do arquivo.");
            }
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Activity
    // ---------------------------------------------------------------------
    pub fn page_activity(&mut self, ui: &mut egui::Ui) {
        if !self.activity_loaded {
            self.load_activity();
        }
        ui.horizontal(|ui| {
            ui.heading("Atividade, Histórico & Uso");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Atualizar").clicked() {
                    self.activity_loaded = false;
                    self.load_activity();
                }
            });
        });
        ui.colored_label(
            MUTED,
            "Ledger local de telemetria (metadados, sem payload de tela nem segredos).",
        );
        ui.add_space(6.0);

        let mut days = self.activity_days;
        ui.horizontal(|ui| {
            ui.label("Período:");
            for option in [1usize, 7, 30] {
                if ui
                    .selectable_label(days == option, format!("{option} dia(s)"))
                    .clicked()
                    && days != option
                {
                    days = option;
                }
            }
        });
        if days != self.activity_days {
            self.activity_days = days;
            self.activity_loaded = false;
            self.load_activity();
        }
        ui.add_space(4.0);
        if let Some(error) = self.activity_error.clone() {
            ui.colored_label(RED, format!("Erro ao ler telemetria: {error}"));
        }

        if let Some(summary) = self.usage.clone() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Resumo de uso").strong().color(ACCENT));
                ui.separator();
                egui::Grid::new("usage_summary_grid")
                    .num_columns(4)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Registros");
                        ui.strong("Tokens entrada");
                        ui.strong("Tokens saída");
                        ui.strong("Custo conhecido");
                        ui.end_row();
                        ui.label(summary.records.to_string());
                        ui.label(summary.input_tokens.to_string());
                        ui.label(summary.output_tokens.to_string());
                        ui.label(ripcord::telemetry::format_cost(
                            summary.known_micro_usd,
                            summary.has_unknown_pricing,
                        ));
                        ui.end_row();
                    });
                ui.label(format!(
                    "Cache: {} · imagens enviadas: {} · frames evitados: {} · chamadas de decisor economizadas: {}",
                    summary.cached_tokens,
                    summary.images_sent,
                    summary.frames_skipped,
                    summary.decider_calls_saved
                ));
                if !summary.by_route.is_empty() {
                    ui.add_space(4.0);
                    egui::Grid::new("usage_routes_grid")
                        .num_columns(5)
                        .striped(true)
                        .spacing([14.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("Papel");
                            ui.strong("Provedor");
                            ui.strong("Modelo");
                            ui.strong("Tokens (in/out)");
                            ui.strong("Custo");
                            ui.end_row();
                            for route in &summary.by_route {
                                ui.label(&route.role);
                                ui.label(&route.provider);
                                ui.label(&route.model);
                                ui.label(format!(
                                    "{} / {}",
                                    route.input_tokens, route.output_tokens
                                ));
                                ui.label(ripcord::telemetry::format_cost(
                                    route.known_micro_usd,
                                    route.has_unknown_pricing,
                                ));
                                ui.end_row();
                            }
                        });
                }
            });
            ui.add_space(4.0);
        }

        let history = self.history.clone();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Histórico recente").strong().color(ACCENT));
            ui.separator();
            if history.is_empty() {
                ui.colored_label(MUTED, "Nenhuma execução registrada neste período.");
            } else {
                egui::Grid::new("history_grid")
                    .num_columns(5)
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Quando (UTC)");
                        ui.strong("Estado");
                        ui.strong("Duração");
                        ui.strong("Turno");
                        ui.strong("Sessão");
                        ui.end_row();
                        for record in history.iter().rev().take(80) {
                            ui.label(backend::format_timestamp_ms(record.timestamp_ms));
                            ui.label(session_state_label(record.state));
                            ui.label(format!("{} ms", record.elapsed_ms));
                            ui.label(record.turn_id.to_string());
                            let id = record.session_id.to_string();
                            ui.monospace(&id[..id.len().min(8)]);
                            ui.end_row();
                        }
                    });
            }
        });
    }

    // ---------------------------------------------------------------------
    // Memory
    // ---------------------------------------------------------------------
    pub fn page_memory(&mut self, ui: &mut egui::Ui) {
        if !self.memory.loaded {
            self.memory_ensure_loaded();
        }
        ui.heading("Memória");
        ui.colored_label(
            MUTED,
            "Memória persistente por perfil (máximo 1500 caracteres, sem segredos). O arquivo é privado do usuário e o daemon é avisado para recarregar quando estiver ativo.",
        );
        ui.add_space(6.0);

        if let Some(path) = self.memory.path.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, "Arquivo:");
                ui.monospace(path.display().to_string());
                if ui.small_button("Recarregar").clicked() {
                    self.memory_refresh();
                }
                if self.status.is_some() && ui.small_button("Avisar daemon").clicked() {
                    self.send_ipc("Recarregar memória", IpcRequest::MemoryReload);
                }
            });
        }
        if let Some(error) = self.memory.error.clone() {
            ui.colored_label(RED, &error);
        }
        ui.add_space(4.0);

        let mut add_clicked = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Adicionar entrada").strong().color(ACCENT));
            ui.separator();
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.memory.add_text)
                        .desired_width(520.0)
                        .hint_text("ex.: O usuário prefere respostas curtas em português."),
                );
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    add_clicked = true;
                }
                if ui.button("Adicionar").clicked() {
                    add_clicked = true;
                }
            });
        });
        if add_clicked {
            self.memory_add();
        }
        ui.add_space(4.0);

        let entries = self.memory.entries.clone();
        let mut filter = self.memory.filter.clone();
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .desired_width(280.0)
                    .hint_text("filtrar entradas"),
            );
            ui.label(format!("{} entrada(s)", entries.len()));
        });
        self.memory.filter = filter.clone();
        let needle = filter.trim().to_lowercase();
        let mut forget_index: Option<usize> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Entradas").strong().color(ACCENT));
            ui.separator();
            let mut shown = 0usize;
            for (index, entry) in entries.iter().enumerate() {
                if !needle.is_empty() && !entry.to_lowercase().contains(&needle) {
                    continue;
                }
                shown += 1;
                ui.horizontal_wrapped(|ui| {
                    ui.monospace(format!("{:>3}", index + 1));
                    ui.label(entry);
                    if ui.small_button("Esquecer").clicked() {
                        forget_index = Some(index);
                    }
                });
            }
            if shown == 0 {
                ui.colored_label(MUTED, "Nenhuma entrada encontrada.");
            }
        });
        if let Some(index) = forget_index {
            self.open_confirm(ConfirmAction::ForgetMemory(index));
        }
    }

    // ---------------------------------------------------------------------
    // Single-window capture authorizations
    // ---------------------------------------------------------------------
    pub fn page_windows(&mut self, ui: &mut egui::Ui) {
        if !self.windows_loaded {
            self.refresh_windows();
        }
        ui.heading("Captura de janela");
        ui.colored_label(
            MUTED,
            "Autorize uma janela específica para captura única via MCP em modo observação (`ripcord mcp --observe-only` / `mcp-http --observe-only`). Sem autorização o servidor recusa a captura; ele não lista nem acessa outras janelas, não usa teclado/mouse/shell e não faz captura contínua nem de tela inteira.",
        );
        ui.add_space(4.0);
        let store_path = self.window_auth_store().path().to_path_buf();
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, "Autorizações:");
            ui.monospace(store_path.display().to_string());
            if ui.small_button("Atualizar lista").clicked() {
                self.refresh_windows();
            }
            if !self.window_auths.is_empty() && ui.small_button("Revogar todas").clicked() {
                self.open_confirm(ConfirmAction::RevokeAllWindows);
            }
        });
        if let Some(error) = self.windows_error.clone() {
            ui.colored_label(RED, error);
        }
        ui.add_space(4.0);

        let auths = self.window_auths.clone();
        let windows = self.window_list.clone();
        let mut action: Option<WindowAction> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Janelas autorizadas").strong().color(ACCENT));
            ui.separator();
            if auths.is_empty() {
                ui.colored_label(
                    MUTED,
                    "Nenhuma janela autorizada. O MCP em modo observação recusará qualquer captura.",
                );
            } else {
                for auth in &auths {
                    let open = windows
                        .iter()
                        .any(|window| window.id.eq_ignore_ascii_case(&auth.window_id));
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            if open { GREEN } else { YELLOW },
                            if open { "aberta" } else { "fechada/oculta" },
                        );
                        ui.label(RichText::new(&auth.title).strong());
                        ui.colored_label(MUTED, auth.app.as_deref().unwrap_or("—"));
                        ui.monospace(format!("pid {} · id {}", auth.pid, auth.window_id));
                        ui.small(format!(
                            "autorizada em {}",
                            backend::format_timestamp_ms(auth.authorized_at_ms)
                        ));
                        if ui.small_button("Revogar").clicked() {
                            action = Some(WindowAction::Revoke(auth.window_id.clone()));
                        }
                    });
                }
            }
        });
        ui.add_space(4.0);

        let mut filter = self.windows_filter.clone();
        ui.horizontal(|ui| {
            ui.label("Filtrar janelas:");
            ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .desired_width(300.0)
                    .hint_text("título ou app"),
            );
            ui.label(format!("{} janela(s) visível(is)", windows.len()));
        });
        self.windows_filter = filter.clone();
        let needle = filter.trim().to_lowercase();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Janelas visíveis (escolha uma para autorizar)")
                    .strong()
                    .color(ACCENT),
            );
            ui.separator();
            let mut shown = 0usize;
            for window in &windows {
                let haystack = format!(
                    "{} {}",
                    window.title,
                    window.app.as_deref().unwrap_or("")
                )
                .to_lowercase();
                if !needle.is_empty() && !haystack.contains(&needle) {
                    continue;
                }
                shown += 1;
                let authorized = auths
                    .iter()
                    .any(|auth| auth.window_id.eq_ignore_ascii_case(&window.id));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&window.title).strong());
                    ui.colored_label(MUTED, window.app.as_deref().unwrap_or("—"));
                    ui.monospace(format!("pid {}", window.pid));
                    ui.small(format!("id {}", window.id));
                    if let Some(bounds) = window.bounds {
                        ui.small(format!("{}×{}", bounds.width, bounds.height));
                    }
                    if authorized {
                        ui.colored_label(GREEN, "autorizada");
                    } else if ui.small_button("Autorizar").clicked() {
                        action = Some(WindowAction::Authorize(window.clone()));
                    }
                });
            }
            if shown == 0 {
                ui.colored_label(MUTED, "Nenhuma janela corresponde ao filtro.");
            }
        });
        ui.add_space(4.0);
        ui.colored_label(
            MUTED,
            "A autorização vale para esta instância da janela (HWND + PID + executável). Se o app fechar ou reiniciar, autorize novamente. A captura é um único snapshot JPEG sob demanda.",
        );

        match action {
            Some(WindowAction::Authorize(window)) => {
                let authorization = window_capture::authorization_for(&window);
                match self.window_auth_store().authorize(authorization) {
                    Ok(_) => {
                        self.refresh_windows();
                        self.notice_success(format!(
                            "Janela `{}` autorizada para captura única via MCP.",
                            window.title
                        ));
                    }
                    Err(error) => self
                        .notice_error(format!("Não foi possível autorizar a janela: {error}")),
                }
            }
            Some(WindowAction::Revoke(id)) => match self.window_auth_store().revoke(&id) {
                Ok(true) => {
                    self.refresh_windows();
                    self.notice_success("Autorização de janela revogada.");
                }
                Ok(false) => {
                    self.refresh_windows();
                    self.notice_info("A janela já não estava autorizada.");
                }
                Err(error) => self.notice_error(format!("Não foi possível revogar: {error}")),
            },
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Integrations
    // ---------------------------------------------------------------------
    pub fn page_integrations(&mut self, ui: &mut egui::Ui) {
        if !self.hosts_loaded {
            self.refresh_hosts();
        }
        ui.heading("Integrações");
        ui.colored_label(
            MUTED,
            "Registre o Ripcord como servidor MCP em agentes locais (só a própria entrada é alterada, com backup automático) e exponha o bridge HTTP loopback para o Vovy.",
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.connect_headless,
                "Registrar com `mcp --headless` (sem HUD/overlay)",
            );
            ui.checkbox(
                &mut self.connect_observe_only,
                "Modo observação (`mcp --observe-only`: só captura de janela autorizada; não disputa runtime.lock)",
            );
        });
        if self.connect_observe_only {
            ui.colored_label(
                GREEN,
                "Modo observação não abre HUD, não usa teclado/mouse/shell, só captura janela autorizada na página Captura de janela e inicia mesmo com outra instância ativa.",
            );
        } else if self.connect_headless {
            ui.colored_label(
                YELLOW,
                "Headless usa NoopOverlay: sem anotações visíveis e sem cartão de Confirm local — use com cautela.",
            );
        }
        ui.add_space(4.0);

        let hosts = self.hosts.clone();
        let binary = backend::ripcord_binary();
        let binary_missing = binary.is_none();
        let connect_inflight = self.connect_inflight;
        let headless = self.connect_headless;
        let observe_only = self.connect_observe_only;
        let mut host_action: Option<HostAction> = None;

        for state in &hosts {
            let label = backend::host_label(state.host);
            let is_codex = state.host == HostKind::Codex;
            let snippet = {
                let exe = binary
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| r"C:\caminho\ripcord.exe".into());
                let args = match (observe_only, headless) {
                    (true, true) => r#"["mcp","--observe-only","--headless"]"#,
                    (true, false) => r#"["mcp","--observe-only"]"#,
                    (false, true) => r#"["mcp","--headless"]"#,
                    (false, false) => r#"["mcp"]"#,
                };
                format!(
                    "[mcp_servers.ripcord]\ncommand = '{exe}'\nargs = {args}\nstartup_timeout_sec = 30\ntool_timeout_sec = 120\nenabled = true"
                )
            };
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(label).strong().size(15.0));
                    if state.exists {
                        ui.colored_label(
                            if state.registered && state.managed {
                                GREEN
                            } else if state.registered {
                                YELLOW
                            } else {
                                MUTED
                            },
                            if state.registered && state.managed {
                                "entrada gerenciada presente"
                            } else if state.registered {
                                "entrada `ripcord` personalizada"
                            } else {
                                "não registrado"
                            },
                        );
                    } else {
                        ui.colored_label(MUTED, "arquivo ainda não existe");
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MUTED, "Config:");
                    ui.monospace(state.path.display().to_string());
                });
                if let Some(error) = &state.error {
                    ui.colored_label(RED, error);
                }
                if state.registered {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(MUTED, "Comando:");
                        ui.monospace(state.command.as_deref().unwrap_or("—"));
                        ui.colored_label(MUTED, "Args:");
                        ui.monospace(if state.args.is_empty() {
                            "[]".to_owned()
                        } else {
                            format!("{:?}", state.args)
                        });
                    });
                    if !state.managed {
                        ui.colored_label(
                            YELLOW,
                            "Esta entrada não foi criada por este binário do Ripcord; o desconectar não a remove.",
                        );
                    }
                }
                if is_codex {
                    ui.colored_label(
                        MUTED,
                        "O ChatGPT/Codex Desktop compartilha o config.toml com o Codex CLI. Reinicie o app ou abra uma nova thread após conectar/desconectar. CODEX_HOME (se definido) é respeitado.",
                    );
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !connect_inflight && !state.registered && !binary_missing,
                            egui::Button::new("Conectar"),
                        )
                        .clicked()
                    {
                        host_action = Some(HostAction::Connect(state.host));
                    }
                    if ui
                        .add_enabled(
                            !connect_inflight && state.registered && state.managed && !binary_missing,
                            egui::Button::new("Desconectar"),
                        )
                        .clicked()
                    {
                        host_action = Some(HostAction::Disconnect(state.host));
                    }
                    if is_codex && ui.button("Copiar bloco TOML").clicked() {
                        ui.ctx().copy_text(snippet.clone());
                    }
                    if connect_inflight {
                        ui.colored_label(YELLOW, "aplicando...");
                    }
                });
                if is_codex {
                    ui.add_space(2.0);
                    ui.label(RichText::new(&snippet).monospace().size(11.0));
                }
            });
            ui.add_space(4.0);
        }
        if binary_missing {
            ui.colored_label(YELLOW, backend::missing_binary_message());
        }
        if ui.button("Atualizar status dos hosts").clicked() {
            host_action = Some(HostAction::Refresh);
        }

        match host_action {
            Some(HostAction::Connect(host)) => {
                self.connect_inflight = true;
                backend::spawn_connect(
                    self.tx.clone(),
                    host,
                    "connect",
                    self.connect_headless,
                    self.connect_observe_only,
                );
            }
            Some(HostAction::Disconnect(host)) => {
                self.connect_inflight = true;
                backend::spawn_connect(self.tx.clone(), host, "disconnect", false, false);
            }
            Some(HostAction::Refresh) => self.refresh_hosts(),
            None => {}
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        // HTTP bridge (Vovy and other Streamable HTTP MCP clients)
        let bridge_running = self.bridge.is_running();
        let bridge_port_open = self.bridge_port_open;
        let bridge_error = self.bridge.last_error.clone();
        let daemon_online = self.status.is_some();
        let mut port = self.bridge.port;
        let token_path = ripcord::mcp_http::default_token_path();
        let url = format!("http://127.0.0.1:{port}/mcp");
        let mut bridge_action: Option<BridgeAction> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Ponte MCP HTTP (Vovy / clientes HTTP)").strong().size(15.0).color(ACCENT));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label("Porta loopback:");
                ui.add_enabled(
                    !bridge_running,
                    egui::DragValue::new(&mut port).range(1024..=65_535),
                );
                if bridge_running {
                    ui.colored_label(GREEN, "• ponte gerenciada por esta janela: rodando");
                } else if bridge_port_open {
                    ui.colored_label(GREEN, "• porta respondendo (outra instância)");
                } else {
                    ui.colored_label(MUTED, "• parada");
                }
            });
            if let Some(error) = &bridge_error {
                ui.colored_label(YELLOW, error);
            }
            if bridge_running && !daemon_online {
                ui.colored_label(
                    YELLOW,
                    "Ponte rodando sem daemon: este processo ocupa runtime.lock. Um `ripcord mcp` normal falhará com \"Another acting Ripcord process already holds runtime.lock\"; use `--observe-only` no cliente ou inicie o daemon para compartilhar o controle via IPC.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, "URL:");
                ui.monospace(&url);
                if ui.small_button("Copiar URL").clicked() {
                    bridge_action = Some(BridgeAction::CopyUrl(url.clone()));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, "Token:");
                ui.monospace(
                    token_path
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "(caminho indisponível)".into()),
                );
                if ui.small_button("Copiar token").clicked() {
                    bridge_action = Some(BridgeAction::CopyToken);
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!bridge_running && !bridge_port_open, egui::Button::new("Iniciar ponte"))
                    .clicked()
                {
                    bridge_action = Some(BridgeAction::Start);
                }
                if ui
                    .add_enabled(bridge_running, egui::Button::new("Parar ponte"))
                    .clicked()
                {
                    bridge_action = Some(BridgeAction::Stop);
                }
            });
            ui.add_space(2.0);
            ui.colored_label(
                MUTED,
                "No Vovy: Connections -> Add custom server -> cole a URL e a chave (token). O Vovy sonda sem chave, recebe 401 sem OAuth e pede a chave; o Confirm local do Ripcord continua obrigatório no HUD e nunca é aprovado pelo Vovy.",
            );
            ui.small("A ponte iniciada por esta janela é encerrada ao fechar o app. O log fica em ~/.config/ripcord/run/mcp-http.log.");
        });
        if port != self.bridge.port {
            self.bridge.set_port(port);
            self.bridge_probe_at = std::time::Instant::now() - std::time::Duration::from_secs(10);
        }
        match bridge_action {
            Some(BridgeAction::Start) => match self.bridge.start(self.config_arg.as_deref()) {
                Ok(()) => {
                    self.bridge_probe_at =
                        std::time::Instant::now() - std::time::Duration::from_secs(10);
                    self.notice_success(format!(
                        "Ponte mcp-http iniciada em http://127.0.0.1:{}/mcp",
                        self.bridge.port
                    ));
                }
                Err(error) => self.notice_error(error),
            },
            Some(BridgeAction::Stop) => {
                self.bridge.stop();
                self.bridge_probe_at = std::time::Instant::now() - std::time::Duration::from_secs(10);
                self.notice_info("Ponte mcp-http parada.");
            }
            Some(BridgeAction::CopyUrl(text)) => {
                ui.ctx().copy_text(text.clone());
                self.notice_info(format!("URL copiada: {text}"));
            }
            Some(BridgeAction::CopyToken) => match token_path {
                Some(path) => match ripcord::mcp_http::load_or_create_token(&path) {
                    Ok(mut token) => {
                        ui.ctx().copy_text(token.clone());
                        token.zeroize();
                        self.notice_success(format!(
                            "Token copiado para a área de transferência (arquivo: {}).",
                            path.display()
                        ));
                    }
                    Err(error) => self.notice_error(format!("Falha ao carregar o token: {error}")),
                },
                None => self.notice_error("Caminho padrão do token indisponível."),
            },
            None => {}
        }

        ui.add_space(10.0);
        let uplinks: Vec<(String, String, String)> = self
            .config
            .uplinks
            .iter()
            .map(|(name, uplink)| {
                (
                    name.clone(),
                    format!("{:?}", uplink.kind),
                    uplink.executable.clone(),
                )
            })
            .collect();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Uplinks ACP / Codex configurados").strong().color(ACCENT));
            ui.separator();
            if uplinks.is_empty() {
                ui.colored_label(
                    MUTED,
                    "Nenhum uplink configurado (seção [uplinks] do ripcord.toml).",
                );
            } else {
                for (name, kind, executable) in &uplinks {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(name);
                        ui.colored_label(ACCENT, kind);
                        ui.monospace(executable);
                    });
                }
            }
        });
    }

    // ---------------------------------------------------------------------
    // Doctor
    // ---------------------------------------------------------------------
    pub fn page_doctor(&mut self, ui: &mut egui::Ui) {
        ui.heading("Diagnóstico");
        ui.colored_label(
            MUTED,
            "Executa `ripcord doctor --json` (checks públicos, sem enviar credenciais) e mostra os resultados. Nada é alterado no sistema.",
        );
        ui.add_space(6.0);

        let mut doctor_action: Option<DoctorAction> = None;
        ui.horizontal_wrapped(|ui| {
            let label = if self.doctor_loading {
                "Executando doctor..."
            } else {
                "Rodar diagnóstico"
            };
            if ui
                .add_enabled(!self.doctor_loading, egui::Button::new(label))
                .clicked()
            {
                doctor_action = Some(DoctorAction::Run);
            }
            if ui
                .add_enabled(
                    self.doctor_report.is_some() && !self.doctor_loading,
                    egui::Button::new("Salvar relatório JSON"),
                )
                .clicked()
            {
                doctor_action = Some(DoctorAction::SaveReport);
            }
            if ui.button("Carregar logs do daemon").clicked() {
                doctor_action = Some(DoctorAction::LoadLogs);
            }
            if self.doctor_loading {
                ui.spinner();
            }
        });
        ui.add_space(4.0);

        if let Some(error) = self.doctor_error.clone() {
            ui.colored_label(RED, format!("Falha no diagnóstico: {error}"));
        }
        if let Some(report) = self.doctor_report.clone() {
            let status = report
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("?");
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Resultado").strong().color(ACCENT));
                    ui.colored_label(
                        if status == "ok" { GREEN } else { YELLOW },
                        if status == "ok" {
                            "tudo certo"
                        } else {
                            "há pontos para revisar"
                        },
                    );
                });
                ui.separator();
                if let Some(checks) = report.get("checks").and_then(serde_json::Value::as_array) {
                    for check in checks {
                        let ok = check.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(false);
                        let name = check
                            .get("name")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("check");
                        let detail = check
                            .get("detail")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(if ok { GREEN } else { RED }, if ok { "OK" } else { "FALHA" });
                            ui.label(RichText::new(doctor_name(name)).strong());
                            ui.label(doctor_text(detail));
                        });
                        if let Some(fix) = check.get("fix").and_then(serde_json::Value::as_str) {
                            ui.colored_label(YELLOW, format!("  Correção: {}", doctor_text(fix)));
                        }
                    }
                }
                if let Some(steps) = report.get("next_steps").and_then(serde_json::Value::as_array)
                    && status != "ok"
                {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Próximos passos").strong());
                    for step in steps {
                        if let Some(text) = step.as_str() {
                            ui.label(format!("• {}", doctor_text(text)));
                        }
                    }
                }
            });
            ui.add_space(4.0);
        }

        if self.logs_loaded {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Logs recentes do daemon").strong().color(ACCENT));
                ui.separator();
                if let Some(error) = &self.logs_error {
                    ui.colored_label(RED, error);
                } else if self.logs.is_empty() {
                    ui.colored_label(MUTED, "Nenhum log encontrado em ~/.config/ripcord/run/daemon.log.");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            for line in self.logs.iter().rev().take(120).collect::<Vec<_>>().into_iter().rev() {
                                ui.monospace(line);
                            }
                        });
                }
            });
            ui.add_space(4.0);
        }

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Ambiente").strong().color(ACCENT));
            ui.separator();
            egui::Grid::new("doctor_env_grid")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    ui.label("ripcord-app");
                    ui.monospace(env!("CARGO_PKG_VERSION"));
                    ui.end_row();
                    ui.label("Binário ripcord");
                    ui.monospace(
                        backend::ripcord_binary()
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|| "(não encontrado)".into()),
                    );
                    ui.end_row();
                    ui.label("Config");
                    ui.monospace(self.config_path.display().to_string());
                    ui.end_row();
                    ui.label("Cofre/env");
                    ui.monospace(backend::env_file_path().display().to_string());
                    ui.end_row();
                    ui.label("Telemetria");
                    ui.monospace(backend::telemetry_dir().display().to_string());
                    ui.end_row();
                    ui.label("IPC");
                    ui.monospace(ripcord::daemon::default_ipc_endpoint().display().to_string());
                    ui.end_row();
                });
        });

        match doctor_action {
            Some(DoctorAction::Run) => {
                self.doctor_loading = true;
                self.doctor_loaded_once = true;
                backend::spawn_doctor(self.tx.clone(), self.config_arg.clone());
            }
            Some(DoctorAction::SaveReport) => {
                if let Some(report) = &self.doctor_report {
                    let path = self.config_dir.join("doctor-report.json");
                    match serde_json::to_string_pretty(report)
                        .map_err(|error| error.to_string())
                        .and_then(|text| {
                            std::fs::write(&path, text).map_err(|error| error.to_string())
                        }) {
                        Ok(()) => self.notice_success(format!(
                            "Relatório sanitizado salvo em {}",
                            path.display()
                        )),
                        Err(error) => self.notice_error(format!("Salvar relatório: {error}")),
                    }
                }
            }
            Some(DoctorAction::LoadLogs) => {
                self.logs_loaded = true;
                match backend::read_daemon_logs() {
                    Ok(lines) => {
                        self.logs = lines;
                        self.logs_error = None;
                    }
                    Err(error) => {
                        self.logs.clear();
                        self.logs_error = Some(error);
                    }
                }
            }
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Raw TOML
    // ---------------------------------------------------------------------
    pub fn page_toml(&mut self, ui: &mut egui::Ui) {
        self.ensure_toml_loaded();
        ui.heading("Configuração avançada (ripcord.toml)");
        ui.colored_label(
            MUTED,
            "Edite o TOML completo com validação ao vivo. Salvar cria backup automático (ripcord.toml.bak-...) e grava atomicamente; nunca salva se a validação falhar.",
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, "Arquivo:");
            ui.monospace(self.config_path.display().to_string());
            if self.toml_dirty {
                ui.colored_label(YELLOW, "alterações não salvas");
            }
            if !self.config_exists {
                ui.colored_label(YELLOW, "arquivo ainda não existe (salvar irá criá-lo)");
            }
        });
        ui.add_space(4.0);

        let response = ui.add(
            egui::TextEdit::multiline(&mut self.toml_text)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(26),
        );
        if response.changed() {
            self.toml_dirty = true;
            self.validate_toml_text();
        }
        match &self.toml_validation {
            Some(Ok(message)) => {
                ui.colored_label(GREEN, message);
            }
            Some(Err(error)) => {
                ui.colored_label(RED, format!("TOML inválido: {error}"));
            }
            None => {}
        }
        ui.add_space(4.0);
        let mut action: Option<TomlAction> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Validar").clicked() {
                action = Some(TomlAction::Validate);
            }
            if ui.button("Salvar com backup").clicked() {
                action = Some(TomlAction::Save);
            }
            if ui.button("Recarregar do disco").clicked() {
                action = Some(TomlAction::Reload);
            }
            if ui.button("Migrar v0.3 (preview)").clicked() {
                action = Some(TomlAction::MigratePreview);
            }
            if ui.button("Migrar v0.3 (aplicar + backup)").clicked() {
                action = Some(TomlAction::MigrateApply);
            }
        });
        match action {
            Some(TomlAction::Validate) => {
                if self.validate_toml_text() {
                    self.notice_success("TOML validado com sucesso.");
                } else {
                    self.notice_error("O TOML contém erros de validação.");
                }
            }
            Some(TomlAction::Save) => self.save_toml(),
            Some(TomlAction::Reload) => {
                self.toml_loaded = false;
                self.ensure_toml_loaded();
                self.notice_info("TOML recarregado do disco.");
            }
            Some(TomlAction::MigratePreview) => {
                backend::spawn_migrate(self.tx.clone(), self.config_path.clone(), false)
            }
            Some(TomlAction::MigrateApply) => {
                backend::spawn_migrate(self.tx.clone(), self.config_path.clone(), true)
            }
            None => {}
        }
    }
}

enum FormAction {
    Save,
    Cancel,
    Test(String),
    Discover(String),
}

enum ProvAction {
    Edit(String, ProviderConfig),
    Duplicate(String, ProviderConfig),
    Test(String),
    Discover(String),
    Remove(String),
}

enum RouteAction {
    Apply {
        role: &'static str,
        provider: String,
        model: String,
    },
    Test(String),
    Discover(String),
}

enum CredAction {
    Save,
    Clear,
    Remove(String),
}

enum ControlAction {
    Save,
    Reload,
    RestoreDefaults,
}

enum UiAction {
    SaveUi,
    SaveRecording,
    Reload,
}

enum HostAction {
    Connect(HostKind),
    Disconnect(HostKind),
    Refresh,
}

enum BridgeAction {
    Start,
    Stop,
    CopyUrl(String),
    CopyToken,
}

enum DoctorAction {
    Run,
    SaveReport,
    LoadLogs,
}

enum TomlAction {
    Validate,
    Save,
    Reload,
    MigratePreview,
    MigrateApply,
}

enum WindowAction {
    Authorize(ripcord::window_capture::WindowDescriptor),
    Revoke(String),
}

fn doctor_name(name: &str) -> &str {
    match name {
        "Physical input monitoring" => "Monitoramento de input físico",
        "Input injection" => "Injeção de input",
        "HUD scale" => "Escala do HUD",
        "Capture exclusion" => "Exclusão do HUD na captura",
        "Screen recording" => "Gravação de tela",
        other => other,
    }
}

fn doctor_text(text: &str) -> String {
    match text {
        "active" => "ativo".into(),
        "available" => "disponível".into(),
        "Native capture cycle check" => "Ciclo de captura nativo verificado".into(),
        "TCP connection failed" => "falha de conexão TCP".into(),
        "Check the configured provider endpoint and network" => {
            "Verifique o endpoint do provedor e a rede".into()
        }
        "HTTP probe failed" => "Sondagem HTTP falhou".into(),
        "No API key configured" => "Nenhuma chave configurada".into(),
        "Run `ripcord run --text-only`" => "Use `ripcord run --text-only` ou configure um provedor".into(),
        other => other.to_owned(),
    }
}

fn draw_hud_preview(ui: &mut egui::Ui, form: &UiForm) {
    ui.label(RichText::new("Prévia ilustrativa do HUD").strong());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(360.0, 150.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(8), Color32::from_rgb(28, 32, 40));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0_f32, Color32::from_rgb(58, 64, 76)),
        egui::StrokeKind::Inside,
    );
    if form.hud_style == ripcord::config::HudStyle::TrayOnly {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "HUD oculto (apenas bandeja)",
            egui::FontId::proportional(14.0),
            MUTED,
        );
        return;
    }
    let size = match form.hud_style {
        ripcord::config::HudStyle::Companion => egui::vec2(130.0, 42.0),
        _ => egui::vec2(104.0, 26.0),
    };
    let margin = 12.0;
    let x = match form.hud_anchor {
        ripcord::config::HudAnchor::TopLeft | ripcord::config::HudAnchor::MiddleLeft | ripcord::config::HudAnchor::BottomLeft => rect.left() + margin,
        ripcord::config::HudAnchor::TopRight | ripcord::config::HudAnchor::MiddleRight | ripcord::config::HudAnchor::BottomRight => rect.right() - margin - size.x,
    };
    let y = match form.hud_anchor {
        ripcord::config::HudAnchor::TopLeft | ripcord::config::HudAnchor::TopRight => rect.top() + margin,
        ripcord::config::HudAnchor::MiddleLeft | ripcord::config::HudAnchor::MiddleRight => rect.center().y - size.y / 2.0,
        ripcord::config::HudAnchor::BottomLeft | ripcord::config::HudAnchor::BottomRight => rect.bottom() - margin - size.y,
    };
    let pill = egui::Rect::from_min_size(egui::pos2(x, y), size);
    painter.rect_filled(pill, egui::CornerRadius::same(10), ACCENT);
    let label = match form.hud_style {
        ripcord::config::HudStyle::Companion => "• Ripcord  [STOP]",
        _ => "• Ripcord  STOP",
    };
    painter.text(
        pill.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );
    painter.text(
        rect.left_bottom() + egui::vec2(10.0, -10.0),
        egui::Align2::LEFT_BOTTOM,
        format!("{} · {}", hud_style_label(form.hud_style), hud_anchor_label(form.hud_anchor)),
        egui::FontId::proportional(11.0),
        MUTED,
    );
}


