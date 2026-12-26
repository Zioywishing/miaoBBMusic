//! Compact JSON encoders for cross-FFI host commands ([`HostImeCommand`] and
//! [`HostTextMenuCommand`]) consumed by Android Kotlin and Web JavaScript host shells.

#![forbid(unsafe_code)]

use std::fmt::Write;

use lim_input::{
    ImeAction, ImeConfig, ImeGeometry, ImeKind, ImeSelection, ImeState, TextAffinity, utf16_len,
};

use crate::types::{HostImeCommand, HostTextMenuCommand};

/// Serializes a slice of [`HostImeCommand`]s as a compact JSON array for Android JNI and Web
/// Emscripten shells.
#[must_use]
pub fn serialize_ime_commands_json(cmds: &[HostImeCommand]) -> String {
    let mut out = String::with_capacity(cmds.len() * 128 + 2);
    out.push('[');
    for (idx, cmd) in cmds.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        match cmd {
            HostImeCommand::Open {
                connection,
                config,
                state,
                geometry,
            } => {
                let _ = write!(
                    out,
                    r#"{{"type":"open","connection":{},"config":"#,
                    connection.0
                );
                write_ime_config_json(&mut out, config);
                out.push_str(r#","state":"#);
                write_ime_state_json(&mut out, state);
                out.push_str(r#","geometry":"#);
                match geometry {
                    Some(g) => write_ime_geometry_json(&mut out, g),
                    None => out.push_str("null"),
                }
                out.push('}');
            }
            HostImeCommand::SetState { connection, state } => {
                let _ = write!(
                    out,
                    r#"{{"type":"setState","connection":{},"state":"#,
                    connection.0
                );
                write_ime_state_json(&mut out, state);
                out.push('}');
            }
            HostImeCommand::SetGeometry {
                connection,
                geometry,
            } => {
                let _ = write!(
                    out,
                    r#"{{"type":"setGeometry","connection":{},"geometry":"#,
                    connection.0
                );
                write_ime_geometry_json(&mut out, geometry);
                out.push('}');
            }
            HostImeCommand::Close { connection } => {
                let _ = write!(out, r#"{{"type":"close","connection":{}}}"#, connection.0);
            }
        }
    }
    out.push(']');
    out
}

/// Serializes a slice of [`HostTextMenuCommand`]s as a compact JSON array for Android JNI and Web
/// Emscripten shells.
#[must_use]
pub fn serialize_text_menu_commands_json(cmds: &[HostTextMenuCommand]) -> String {
    let mut out = String::with_capacity(cmds.len() * 128 + 2);
    out.push('[');
    for (idx, cmd) in cmds.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        match cmd {
            HostTextMenuCommand::Show(req) => {
                let escaped = json_escape(&req.selected_text);
                let _ = write!(out, r#"{{"op":"show","token":{},"x":"#, req.token.0);
                write_f32_json(&mut out, req.anchor_rect.x);
                out.push_str(r#","y":"#);
                write_f32_json(&mut out, req.anchor_rect.y);
                out.push_str(r#","width":"#);
                write_f32_json(&mut out, req.anchor_rect.width);
                out.push_str(r#","height":"#);
                write_f32_json(&mut out, req.anchor_rect.height);
                let _ = write!(
                    out,
                    r#","selectedText":"{escaped}","editable":{},"actions":{}}}"#,
                    req.editable, req.actions.0
                );
            }
            HostTextMenuCommand::UpdateAnchor { token, anchor_rect } => {
                let _ = write!(out, r#"{{"op":"updateAnchor","token":{},"x":"#, token.0);
                write_f32_json(&mut out, anchor_rect.x);
                out.push_str(r#","y":"#);
                write_f32_json(&mut out, anchor_rect.y);
                out.push_str(r#","width":"#);
                write_f32_json(&mut out, anchor_rect.width);
                out.push_str(r#","height":"#);
                write_f32_json(&mut out, anchor_rect.height);
                out.push('}');
            }
            HostTextMenuCommand::Hide { token } => {
                let _ = write!(out, r#"{{"op":"hide","token":{}}}"#, token.0);
            }
        }
    }
    out.push(']');
    out
}

/// Escapes a UTF-8 string for safe embedding inside a JSON string literal.
#[must_use]
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn write_ime_config_json(out: &mut String, cfg: &ImeConfig) {
    let kind = match cfg.kind {
        ImeKind::Text => "text",
        ImeKind::Number => "number",
        ImeKind::Decimal => "decimal",
        ImeKind::Email => "email",
        ImeKind::Url => "url",
        ImeKind::Phone => "phone",
        ImeKind::None => "none",
    };
    let action = match cfg.action {
        ImeAction::Done => "done",
        ImeAction::Search => "search",
        ImeAction::Go => "go",
        ImeAction::Send => "send",
        ImeAction::Next => "next",
        ImeAction::Previous => "previous",
        ImeAction::Newline => "newline",
        ImeAction::None => "none",
    };
    let _ = write!(
        out,
        r#"{{"kind":"{kind}","action":"{action}","obscure":{},"multiline":{},"autocorrect":{}}}"#,
        cfg.obscure, cfg.multiline, cfg.autocorrect
    );
}

fn write_ime_state_json(out: &mut String, state: &ImeState) {
    let total = utf16_len(&state.text);
    let sel = state
        .selection
        .unwrap_or_else(|| ImeSelection::collapsed(total));
    let affinity = match sel.affinity {
        TextAffinity::Upstream => "upstream",
        TextAffinity::Downstream => "downstream",
    };
    let escaped = json_escape(&state.text);
    let _ = write!(
        out,
        r#"{{"text":"{escaped}","selectionBase":{},"selectionExtent":{},"affinity":"{affinity}","composingStart":"#,
        sel.base, sel.extent
    );
    match state.composing {
        Some(r) => {
            let _ = write!(out, r#"{},"composingEnd":{}}}"#, r.start, r.end);
        }
        None => out.push_str(r#"null,"composingEnd":null}"#),
    }
}

fn write_f32_json(out: &mut String, v: f32) {
    let safe = if v.is_finite() { v } else { 0.0 };
    let _ = write!(out, "{safe}");
}

fn write_ime_geometry_json(out: &mut String, geom: &ImeGeometry) {
    out.push_str(r#"{"caret":["#);
    write_f32_json(out, geom.caret_rect.x);
    out.push(',');
    write_f32_json(out, geom.caret_rect.y);
    out.push(',');
    write_f32_json(out, geom.caret_rect.width);
    out.push(',');
    write_f32_json(out, geom.caret_rect.height);
    out.push_str(r#"],"composing":"#);
    match geom.composing_rect {
        Some(r) => {
            out.push('[');
            write_f32_json(out, r.x);
            out.push(',');
            write_f32_json(out, r.y);
            out.push(',');
            write_f32_json(out, r.width);
            out.push(',');
            write_f32_json(out, r.height);
            out.push(']');
        }
        None => out.push_str("null"),
    }
    out.push_str(r#","transform":["#);
    for (i, &m) in geom.transform_4x4.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_f32_json(out, m);
    }
    out.push_str("]}");
}

#[cfg(test)]
mod tests {
    use lim_input::{ImeConnectionId, InputRect, Utf16Range};

    use super::*;
    use crate::types::{TextMenuActions, TextMenuRequest, TextMenuToken};

    #[test]
    fn ime_commands_json_encodes_all_variants_and_escapes_text() {
        let state = ImeState {
            text: "a\"b\\c\n".into(),
            selection: Some(ImeSelection {
                base: 1,
                extent: 4,
                affinity: TextAffinity::Upstream,
            }),
            composing: Some(Utf16Range::new(2, 4)),
        };
        let geom = ImeGeometry::with_transform(
            InputRect::new(10.0, 20.0, 2.0, 18.0),
            Some(InputRect::new(10.0, 20.0, 40.0, 18.0)),
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 100.0, 40.0, 0.0, 1.0,
            ],
        );
        let cmds = [
            HostImeCommand::Open {
                connection: ImeConnectionId(1),
                config: ImeConfig {
                    kind: ImeKind::Email,
                    action: ImeAction::Search,
                    obscure: false,
                    multiline: false,
                    autocorrect: true,
                },
                state: state.clone(),
                geometry: Some(geom),
            },
            HostImeCommand::SetState {
                connection: ImeConnectionId(1),
                state,
            },
            HostImeCommand::SetGeometry {
                connection: ImeConnectionId(1),
                geometry: geom,
            },
            HostImeCommand::Close {
                connection: ImeConnectionId(1),
            },
        ];
        let json = serialize_ime_commands_json(&cmds);
        assert!(json.contains(r#""type":"open","connection":1"#));
        assert!(json.contains(r#""kind":"email","action":"search""#));
        assert!(json.contains(r#""text":"a\"b\\c\n""#));
        assert!(json.contains(r#""affinity":"upstream""#));
        assert!(json.contains(r#""composingStart":2,"composingEnd":4"#));
        assert!(json.contains(r#""transform":[1,0,0,0,0,1,0,0,0,0,1,0,100,40,0,1]"#));
        assert!(json.contains(r#""type":"setState""#));
        assert!(json.contains(r#""type":"setGeometry""#));
        assert!(json.ends_with(r#"{"type":"close","connection":1}]"#));
    }

    #[test]
    fn text_menu_commands_json_encodes_all_variants() {
        let cmds = [
            HostTextMenuCommand::Show(TextMenuRequest {
                token: TextMenuToken(3),
                anchor_rect: InputRect::new(12.0, 34.0, 56.0, 20.0),
                selected_text: "hello \"world\"".into(),
                editable: true,
                actions: TextMenuActions::COPY.union(TextMenuActions::PASTE),
            }),
            HostTextMenuCommand::UpdateAnchor {
                token: TextMenuToken(3),
                anchor_rect: InputRect::new(20.0, 40.0, 50.0, 20.0),
            },
            HostTextMenuCommand::Hide {
                token: TextMenuToken(3),
            },
        ];
        let json = serialize_text_menu_commands_json(&cmds);
        assert!(json.contains(r#""op":"show","token":3"#));
        assert!(json.contains(r#""selectedText":"hello \"world\"""#));
        assert!(json.contains(r#""editable":true,"actions":6"#));
        assert!(json.contains(r#""op":"updateAnchor","token":3"#));
        assert!(json.ends_with(r#"{"op":"hide","token":3}]"#));
    }
}
