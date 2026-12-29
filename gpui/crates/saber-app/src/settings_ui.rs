use super::*;

impl SaberApp {
    pub(crate) fn render_settings_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let mode = normalize_theme_mode(&self.config.theme_mode);
        let current_theme = normalize_theme_id(&self.config.theme);
        let mut tabs = div().flex().items_center().gap_1();
        for section in SettingsSection::ALL {
            tabs = tabs.child(self.small_button(
                format!("settings-tab-{:?}", section),
                section.label().into(),
                self.settings_section == section,
                cx,
                move |app, _window, cx| {
                    app.settings_section = section;
                    app.font_picker = None;
                    app.recording_binding = None;
                    app.binding_error = None;
                    cx.notify();
                },
            ));
        }
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(font_px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Settings"),
            )
            .child(
                div()
                    .text_size(font_px(9.5))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} · {}",
                        THEME_OPTIONS
                            .iter()
                            .find(|option| option.id == current_theme)
                            .map(|option| option.label)
                            .unwrap_or("Saber"),
                        mode.label()
                    )),
            );

        let content = match self.settings_section {
            SettingsSection::Appearance => {
                let mut theme_rows: Vec<AnyElement> = Vec::new();
                for chunk in THEME_OPTIONS.chunks(2) {
                    let mut row = div().flex().items_stretch().gap_2();
                    for option in chunk {
                        let active = current_theme == option.id;
                        let preview = option.preview(mode);
                        let option_id = option.id.to_string();
                        let card = div()
                            .id(format!("theme-card-{}", option.id))
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .min_w(px(0.0))
                            .p_2()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(if active { 0x263452 } else { CANVAS })),
                                Some((
                                    if active { 2.0 } else { 1.0 },
                                    rgb(if active { ACCENT } else { BORDER }),
                                )),
                                5.0,
                            ))
                            .cursor_pointer()
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                app.set_theme(&option_id, cx);
                            }))
                            .child(
                                div()
                                    .relative()
                                    .w(px(48.0))
                                    .h(px(32.0))
                                    .flex_none()
                                    .child(chamfer_surface(
                                        Some(raw_rgb(preview.background)),
                                        Some((1.0, raw_rgb(preview.surface))),
                                        3.0,
                                    ))
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(6.0))
                                            .top(px(6.0))
                                            .w(px(20.0))
                                            .h(px(4.0))
                                            .child(chamfer_surface(
                                                Some(raw_rgb(preview.text)),
                                                None,
                                                1.5,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(6.0))
                                            .bottom(px(6.0))
                                            .right(px(6.0))
                                            .h(px(7.0))
                                            .child(chamfer_surface(
                                                Some(raw_rgb(preview.surface)),
                                                None,
                                                2.0,
                                            ))
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(3.0))
                                                    .top(px(2.0))
                                                    .w(px(8.0))
                                                    .h(px(3.0))
                                                    .child(chamfer_surface(
                                                        Some(raw_rgb(preview.accent)),
                                                        None,
                                                        1.0,
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_size(font_px(11.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(rgb(TEXT))
                                                    .child(option.label),
                                            )
                                            .when(active, |row| {
                                                row.child(
                                                    div()
                                                        .text_size(font_px(9.0))
                                                        .text_color(rgb(ACCENT))
                                                        .child("●"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(font_px(9.0))
                                            .text_color(rgb(MUTED))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(option.description),
                                    ),
                            );
                        row = row.child(card);
                    }
                    if chunk.len() == 1 {
                        row = row.child(div().flex_1());
                    }
                    theme_rows.push(row.into_any_element());
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(font_px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Color mode"),
                                    )
                                    .child(div().text_size(font_px(9.5)).text_color(rgb(MUTED)).child(
                                        "Switch every theme between its dark and light palette.",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(self.small_button(
                                        "theme-mode-dark".into(),
                                        "Dark".into(),
                                        mode == ThemeMode::Dark,
                                        cx,
                                        |app, _window, cx| {
                                            app.set_theme_mode(ThemeMode::Dark, cx);
                                        },
                                    ))
                                    .child(self.small_button(
                                        "theme-mode-light".into(),
                                        "Light".into(),
                                        mode == ThemeMode::Light,
                                        cx,
                                        |app, _window, cx| {
                                            app.set_theme_mode(ThemeMode::Light, cx);
                                        },
                                    )),
                            ),
                    )
                    .children(theme_rows)
                    .child(
                        div().text_size(font_px(9.5)).text_color(rgb(MUTED)).child(
                            "Theme and mode are saved to config.json and applied immediately.",
                        ),
                    )
                    .into_any_element()
            }
            SettingsSection::Fonts => {
                let ui_current = self.current_font_family(FontTarget::Ui).to_string();
                let code_current = self.current_font_family(FontTarget::Code).to_string();
                let missing = [ui_current.as_str(), code_current.as_str()]
                    .into_iter()
                    .filter(|family| {
                        !family.is_empty()
                            && !self
                                .available_fonts
                                .iter()
                                .any(|available| available == family)
                    })
                    .collect::<Vec<_>>();
                let note = if missing.is_empty() {
                    "Font selections and text size are saved to config.json and applied immediately. The terminal keeps its dedicated monospace family while scaling its text.".to_string()
                } else {
                    format!(
                        "{} not found in installed fonts; GPUI will use a fallback. The terminal keeps its dedicated monospace family while scaling its text.",
                        missing.join(", ")
                    )
                };
                let mut content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(font_px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Typography"),
                                    )
                                    .child(
                                        div().text_size(font_px(9.5)).text_color(rgb(MUTED)).child(
                                            format!(
                                                "Choose from {} installed font families.",
                                                self.available_fonts.len()
                                            ),
                                        ),
                                    ),
                            )
                            .child(self.secondary_button(
                                "Reset to defaults",
                                cx,
                                |app, _window, cx| {
                                    app.reset_font_families(cx);
                                },
                            )),
                    )
                    .child(self.render_font_scale_row(cx))
                    .child(self.render_font_row(FontTarget::Ui, cx));
                if self
                    .font_picker
                    .as_ref()
                    .is_some_and(|picker| picker.target == FontTarget::Ui)
                {
                    content = content.child(self.render_font_picker_panel(FontTarget::Ui, cx));
                }
                content = content.child(self.render_font_row(FontTarget::Code, cx));
                if self
                    .font_picker
                    .as_ref()
                    .is_some_and(|picker| picker.target == FontTarget::Code)
                {
                    content = content.child(self.render_font_picker_panel(FontTarget::Code, cx));
                }
                content
                    .child(
                        div().text_size(font_px(9.5)).text_color(rgb(MUTED)).child(note),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_2()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(PANEL_ALT)),
                                Some((1.0, rgb(BORDER))),
                                5.0,
                            ))
                            .child(
                                div()
                                    .text_size(font_px(9.0))
                                    .text_color(rgb(MUTED))
                                    .child("Interface preview"),
                            )
                            .child(
                                div()
                                    .font_family(ui_font_family())
                                    .text_size(font_px(13.0))
                                    .text_color(rgb(TEXT))
                                    .child(
                                        "The quick brown fox jumps over the lazy dog — Saber Foundry",
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(font_px(9.0))
                                    .text_color(rgb(MUTED))
                                    .child("Code preview"),
                            )
                            .child(
                                div()
                                    .font_family(code_font_family())
                                    .text_size(font_px(10.5))
                                    .text_color(rgb(TEXT))
                                    .child(
                                        "fn main() { println!(\"Hello, Saber\"); }  // 0123456789",
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            SettingsSection::Shortcuts => {
                let mut shortcut_rows: Vec<AnyElement> = Vec::new();
                for chunk in KEYBINDING_ACTIONS.chunks(2) {
                    let mut row = div().flex().items_center().gap_2();
                    for action in chunk {
                        let binding = self
                            .config
                            .keybindings
                            .get(action.id)
                            .cloned()
                            .unwrap_or_default();
                        let recording = self.recording_binding.as_deref() == Some(action.id);
                        let action_id = action.id.to_string();
                        let label = if recording {
                            "Press keys…".to_string()
                        } else if binding.is_empty() {
                            "Unbound".to_string()
                        } else {
                            binding
                        };
                        let scope = match action.scope {
                            saber_core::keybindings::KeybindingScope::Global => "global",
                            saber_core::keybindings::KeybindingScope::Graph => "graph",
                        };
                        row = row.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .w(px(286.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .child(
                                            div()
                                                .text_size(font_px(10.5))
                                                .text_color(rgb(TEXT))
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .child(action.label),
                                        )
                                        .child(
                                            div()
                                                .text_size(font_px(9.0))
                                                .text_color(rgb(MUTED))
                                                .child(format!("{} · {}", action.group, scope)),
                                        ),
                                )
                                .child(self.small_button(
                                    format!("keybind-btn-{}", action.id),
                                    label,
                                    recording,
                                    cx,
                                    move |app, _window, cx| {
                                        app.start_binding_recording(action_id.clone(), cx);
                                    },
                                )),
                        );
                    }
                    shortcut_rows.push(row.into_any_element());
                }
                let mut content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(font_px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Keyboard shortcuts"),
                                    )
                                    .child(
                                        div()
                                            .text_size(font_px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child("Click a shortcut, then press the new key combination. Esc cancels recording."),
                                    ),
                            )
                            .child(self.secondary_button(
                                "Restore defaults",
                                cx,
                                |app, _window, cx| {
                                    app.restore_default_keybindings(cx);
                                },
                            )),
                    )
                    .child(div().flex().flex_col().gap_1().children(shortcut_rows));
                if let Some(error) = &self.binding_error {
                    content = content.child(
                        div()
                            .text_size(font_px(10.5))
                            .text_color(rgb(ERROR))
                            .child(error.clone()),
                    );
                }
                content.into_any_element()
            }
            SettingsSection::OpenCode => {
                let (settings_status_text, settings_status_color) = if self.settings_testing {
                    ("Testing OpenCode connection…".to_string(), MUTED)
                } else {
                    match &self.settings_status {
                        Some((true, message)) => (message.clone(), OK),
                        Some((false, message)) => (message.clone(), ERROR),
                        None => ("Not tested".to_string(), MUTED),
                    }
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(font_px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("OpenCode connection"),
                    )
                    .child(
                        div()
                            .text_size(font_px(9.5))
                            .text_color(rgb(MUTED))
                            .child("The CLI used for background agent sessions. Credentials stay in config.json."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(font_px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Executable"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-executable".into(),
                                    &self.settings_executable.value,
                                    self.settings_executable.cursor,
                                    self.settings_focus == SettingsField::Executable,
                                    "opencode",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::Executable;
                                        app.begin_modal_field_editing();
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(font_px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Server URL"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-server-url".into(),
                                    &self.settings_server_url.value,
                                    self.settings_server_url.cursor,
                                    self.settings_focus == SettingsField::ServerUrl,
                                    "blank for local OpenCode",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::ServerUrl;
                                        app.begin_modal_field_editing();
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(font_px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Password"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-password".into(),
                                    &self.settings_password.value,
                                    self.settings_password.cursor,
                                    self.settings_focus == SettingsField::Password,
                                    "optional server password",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::Password;
                                        app.begin_modal_field_editing();
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(font_px(10.5))
                            .text_color(rgb(settings_status_color))
                            .child(settings_status_text),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.secondary_button(
                                "Test connection",
                                cx,
                                |app, _window, cx| {
                                    app.test_opencode_connection_from_settings(cx);
                                },
                            ))
                            .child(self.primary_button(
                                "Save connection",
                                cx,
                                |app, _window, cx| {
                                    app.save_opencode_settings(cx);
                                },
                            ))
                            .child(self.secondary_button("Clear", cx, |app, _window, cx| {
                                app.clear_opencode_settings(cx);
                            })),
                    )
                    .into_any_element()
            }
            SettingsSection::General => {
                let edge_label = self.config.edge_style.label();
                let backend_text = if self.backend.ok {
                    format!(
                        "{} · {}",
                        self.backend.display_label(),
                        self.backend.backend_path.as_deref().unwrap_or("")
                    )
                } else {
                    self.backend
                        .message
                        .clone()
                        .unwrap_or_else(|| "unavailable".into())
                };
                let config_path_text = config_path()
                    .map(|path| path.to_string_lossy().to_string())
                    .unwrap_or_else(|error| error);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(setting_row("Config file", config_path_text))
                    .child(setting_row(
                        "Keybindings",
                        format!("{} configured", self.config.keybindings.len()),
                    ))
                    .child(setting_row(
                        "Recent projects",
                        format!("{} saved", self.config.recent_projects.len()),
                    ))
                    .child(setting_row("Edge style", edge_label.to_string()))
                    .child(setting_row(
                        "Grid snap",
                        if self.config.snap_to_grid {
                            format!("On ({GRID_SIZE:.0} px grid)")
                        } else {
                            "Off".into()
                        },
                    ))
                    .child(setting_row("Compiler backend", backend_text))
                    .child(
                        div()
                            .mt_1()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .id("settings-edge-style")
                                    .px_3()
                                    .py_1()
                                    .relative()
                                    .child(chamfer_surface(
                                        Some(rgb(PANEL_ALT)),
                                        Some((1.0, rgb(BORDER))),
                                        5.0,
                                    ))
                                    .cursor_pointer()
                                    .text_size(font_px(12.0))
                                    .text_color(rgb(TEXT))
                                    .child(format!("Edge style: {edge_label}"))
                                    .on_click(cx.listener(
                                        |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.config.edge_style = app.config.edge_style.next();
                                            app.save_config_best_effort();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("settings-grid-snap")
                                    .px_3()
                                    .py_1()
                                    .relative()
                                    .child(chamfer_surface(
                                        Some(rgb(PANEL_ALT)),
                                        Some((1.0, rgb(BORDER))),
                                        5.0,
                                    ))
                                    .cursor_pointer()
                                    .text_size(font_px(12.0))
                                    .text_color(rgb(TEXT))
                                    .child(format!(
                                        "Grid snap: {}",
                                        if self.config.snap_to_grid {
                                            "on"
                                        } else {
                                            "off"
                                        }
                                    ))
                                    .on_click(cx.listener(
                                        |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.config.snap_to_grid = !app.config.snap_to_grid;
                                            app.save_config_best_effort();
                                            cx.notify();
                                        },
                                    )),
                            ),
                    )
                    .into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child(self.render_modal_filter_row(cx))
            .child(tabs)
            .child(
                div()
                    .id("settings-content")
                    .min_h(px(320.0))
                    .max_h(px(460.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .child(content),
            )
            .child(div().flex().justify_end().child(self.primary_button(
                "Close",
                cx,
                |app, window, cx| {
                    app.modal = None;
                    app.font_picker = None;
                    app.recording_binding = None;
                    app.binding_error = None;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                },
            )))
            .into_any_element()
    }

    fn render_font_scale_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let scale = normalize_font_scale(self.config.font_scale);
        let percent = (scale * 100.0).round() as i32;
        let fraction =
            ((scale - MIN_FONT_SCALE) / (MAX_FONT_SCALE - MIN_FONT_SCALE)).clamp(0.0, 1.0);
        let slider_id = "font-scale-slider";
        let hovered = self.hovered_control.as_deref() == Some(slider_id);
        let track = self.font_scale_track.clone();
        let min_percent = (MIN_FONT_SCALE * 100.0).round() as i32;
        let max_percent = (MAX_FONT_SCALE * 100.0).round() as i32;
        let step_percent = (FONT_SCALE_STEP * 100.0).round() as i32;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(font_px(11.0))
                                    .text_color(rgb(TEXT))
                                    .child("Text size"),
                            )
                            .child(div().text_size(font_px(9.5)).text_color(rgb(MUTED)).child(
                                format!(
                                    "Scale text across the app ({min_percent}%–{max_percent}%)."
                                ),
                            )),
                    )
                    .child(
                        div()
                            .text_size(font_px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ACCENT))
                            .child(format!("{percent}%")),
                    ),
            )
            .child(
                div()
                    .id(slider_id)
                    .relative()
                    .w_full()
                    .h(px(28.0))
                    .cursor_pointer()
                    .role(Role::Slider)
                    .aria_label(SharedString::from("Font size"))
                    .aria_numeric_value(percent as f64)
                    .aria_min_numeric_value(min_percent as f64)
                    .aria_max_numeric_value(max_percent as f64)
                    .aria_numeric_value_step(step_percent as f64)
                    .aria_value(SharedString::from(format!("{percent}%")))
                    .on_a11y_action(AccessibleAction::Increment, {
                        let this = cx.entity().downgrade();
                        move |_, _, cx| {
                            this.update(cx, |this, cx| {
                                this.adjust_font_scale_steps(1, cx);
                            })
                            .ok();
                        }
                    })
                    .on_a11y_action(AccessibleAction::Decrement, {
                        let this = cx.entity().downgrade();
                        move |_, _, cx| {
                            this.update(cx, |this, cx| {
                                this.adjust_font_scale_steps(-1, cx);
                            })
                            .ok();
                        }
                    })
                    .on_hover(hover_listener(cx, slider_id))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, event: &MouseDownEvent, _window, cx| {
                            app.begin_font_scale_drag(event.position.x.as_f32(), cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(10.0))
                            .right(px(10.0))
                            .top(px(11.0))
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(rgb(if hovered { 0x33405c } else { CANVAS }))
                            .border_1()
                            .border_color(rgb(if hovered { ACCENT } else { BORDER }))
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(relative(fraction))
                                    .rounded(px(2.0))
                                    .bg(rgb(ACCENT)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(relative(fraction))
                                    .top(px(-4.0))
                                    .ml(px(-7.0))
                                    .w(px(14.0))
                                    .h(px(14.0))
                                    .rounded(px(7.0))
                                    .bg(rgb(TEXT))
                                    .border_1()
                                    .border_color(rgb(ACCENT)),
                            ),
                    )
                    .child(
                        canvas(
                            move |bounds, _window, _cx| {
                                track.set((
                                    bounds.origin.x.as_f32() + 10.0,
                                    (bounds.size.width.as_f32() - 20.0).max(1.0),
                                ));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(font_px(9.0))
                    .text_color(rgb(MUTED))
                    .child(format!("{min_percent}%"))
                    .child("100%")
                    .child(format!("{max_percent}%")),
            )
            .into_any_element()
    }

    fn render_font_row(&self, target: FontTarget, cx: &mut Context<Self>) -> AnyElement {
        let current = self.current_font_family(target).to_string();
        let display = if current.is_empty() {
            target.default_label().to_string()
        } else {
            current
        };
        let open = self
            .font_picker
            .as_ref()
            .is_some_and(|picker| picker.target == target);
        let (title, subtitle) = match target {
            FontTarget::Ui => (
                "Interface font",
                "Used across the app shell, panels, dialogs, and controls.",
            ),
            FontTarget::Code => (
                "Code font",
                "Used for code text, node literals, sidecar editors, and input fields.",
            ),
        };
        let combo_id = format!("font-combo-{}", target.id());
        let hovered = self.hovered_control.as_deref() == Some(combo_id.as_str());
        let fill = if open {
            rgb(0x263452)
        } else if hovered {
            rgb(0x263046)
        } else {
            rgb(CANVAS)
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(font_px(11.0))
                            .text_color(rgb(TEXT))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(font_px(9.5))
                            .text_color(rgb(MUTED))
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .id(combo_id.clone())
                    .w(px(250.0))
                    .px_2()
                    .py_1()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(chamfer_surface(
                        Some(fill),
                        Some((1.0, if open { rgb(ACCENT) } else { rgb(BORDER) })),
                        4.0,
                    ))
                    .on_hover(hover_listener(cx, combo_id))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        app.toggle_font_picker(target, cx);
                    }))
                    .child(
                        div()
                            .text_size(font_px(11.0))
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(display),
                    )
                    .child(
                        div()
                            .text_size(font_px(9.0))
                            .text_color(rgb(MUTED))
                            .child(if open { "▴" } else { "▾" }),
                    ),
            )
            .into_any_element()
    }

    fn render_font_picker_panel(&self, target: FontTarget, cx: &mut Context<Self>) -> AnyElement {
        let Some(picker) = self.font_picker.as_ref() else {
            return div().into_any_element();
        };
        let choices = self.font_picker_choices();
        let highlighted = picker.highlighted.min(choices.len().saturating_sub(1));
        let current = self.current_font_family(target).to_string();
        let mut list = div()
            .id(format!("font-picker-list-{}", target.id()))
            .flex()
            .flex_col()
            .max_h(px(156.0))
            .overflow_y_scroll()
            .track_scroll(&self.font_picker_scroll);
        if choices.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_2()
                    .text_size(font_px(10.5))
                    .text_color(rgb(MUTED))
                    .child("No matching installed fonts"),
            );
        }
        for (index, choice) in choices.into_iter().enumerate() {
            let id = format!("font-choice-{}-{index}", target.id());
            let hovered = self.hovered_control.as_deref() == Some(id.as_str());
            let active = index == highlighted;
            let selected = choice.value == current;
            let value = choice.value.clone();
            let installed = choice.installed;
            let label = choice.label.clone();
            let mut row = div()
                .id(id.clone())
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_0p5()
                .relative()
                .cursor_pointer()
                .on_hover(hover_listener(cx, id))
                .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                    app.set_font_family(target, &value, cx);
                }))
                .child(chamfer_surface(
                    Some(if active {
                        rgb(0x263452)
                    } else if hovered {
                        rgb(0x263046)
                    } else {
                        rgb(CANVAS)
                    }),
                    None,
                    3.0,
                ))
                .child(
                    div()
                        .text_size(font_px(11.0))
                        .text_color(rgb(if installed { TEXT } else { WARNING }))
                        .child(label),
                );
            if selected {
                row = row.child(
                    div()
                        .text_size(font_px(9.0))
                        .text_color(rgb(ACCENT))
                        .child("●"),
                );
            }
            list = list.child(row);
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .relative()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                5.0,
            ))
            .child(input_box(
                format!("settings-font-search-{}", target.id()),
                &picker.query.value,
                picker.query.cursor,
                true,
                "Search installed fonts…",
            ))
            .child(list)
            .child(
                div()
                    .text_size(font_px(9.0))
                    .text_color(rgb(MUTED))
                    .child("Type to filter · ↑↓ navigate · Enter apply · Esc close"),
            )
            .into_any_element()
    }
}
