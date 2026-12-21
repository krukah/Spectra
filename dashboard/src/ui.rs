//! Drawing. Kept deliberately thin — this is the one layer a test cannot
//! meaningfully assert on, so as little logic as possible lives here.

use ratatui::prelude::*;
use ratatui::widgets::{Block, Cell, Paragraph, Row, Table};

use flips_dash::oui::Oui;
use flips_dash::record::format_mac;
use flips_dash::state::{Dashboard, SortKey};

use crate::App;

/// Signal strength as a bar. RSSI is negative dBm: about -30 is right next to
/// the antenna, -95 is the noise floor.
fn signal_bar(rssi: i32, width: usize) -> String {
    let t = ((rssi + 95) as f32 / 65.0).clamp(0.0, 1.0);
    let filled = ((t * width as f32).round() as usize).min(width);
    let mut s = "█".repeat(filled);
    s.push_str(&"░".repeat(width - filled));
    s
}

fn signal_color(rssi: i32) -> Color {
    match rssi {
        r if r >= -55 => Color::Green,
        r if r >= -70 => Color::Yellow,
        r if r >= -85 => Color::LightRed,
        _ => Color::DarkGray,
    }
}

/// Compact age: `4s`, `3m`, `2h`.
fn age(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else {
        format!("{}h", s / 3600)
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    let [header, networks, clients, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(8),
        Constraint::Length(9),
        Constraint::Length(1),
    ])
    .areas(f.area());

    draw_header(f, header, app);
    draw_networks(f, networks, app);
    draw_clients(f, clients, app);
    draw_footer(f, footer, app);
}

fn draw_header(f: &mut Frame, area: Rect, app: &App) {
    let d = &app.dash;
    let mut spans = vec![
        Span::styled("flips", Style::new().fg(Color::Cyan).bold()),
        Span::raw("  "),
        Span::styled(&app.source_label, Style::new().fg(Color::DarkGray)),
        Span::raw("   "),
        Span::styled(
            format!("{} networks", d.networks.len()),
            Style::new().fg(Color::White).bold(),
        ),
        Span::raw("  "),
        Span::styled(
            format!("{} clients", d.clients.len()),
            Style::new().fg(Color::White).bold(),
        ),
    ];

    if let Some(s) = d.status {
        // drop>0 means the firmware's writer could not keep up — worth
        // colouring, since it silently costs you frames.
        let drop_style = if s.dropped > 0 {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        spans.push(Span::raw("   "));
        spans.push(Span::styled(
            format!(
                "board up {}  seen {}  mgmt {}",
                age(s.up_secs * 1000),
                s.seen,
                s.mgmt
            ),
            Style::new().fg(Color::DarkGray),
        ));
        spans.push(Span::raw("  "));
        spans.push(Span::styled(format!("drop {}", s.dropped), drop_style));
    }

    if app.paused {
        spans.push(Span::raw("   "));
        spans.push(Span::styled(
            " PAUSED ",
            Style::new().bg(Color::Yellow).fg(Color::Black).bold(),
        ));
    }

    let channels = d.channels_seen();
    let ch_line = if channels.is_empty() {
        "no channels seen yet".to_string()
    } else {
        format!(
            "channels: {}",
            channels
                .iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };

    let body = Text::from(vec![
        Line::from(spans),
        Line::from(Span::styled(ch_line, Style::new().fg(Color::DarkGray))),
    ]);

    f.render_widget(Paragraph::new(body).block(Block::bordered()), area);
}

fn draw_networks(f: &mut Frame, area: Rect, app: &App) {
    let rows: Vec<Row> = app
        .dash
        .sorted_networks(app.sort, &app.filter)
        .into_iter()
        .map(|n| {
            let vendor = app.oui.describe(&n.bssid);
            let deauth = if n.deauths > 0 {
                Span::styled(
                    format!(" !{}", n.deauths),
                    Style::new().fg(Color::Red).bold(),
                )
            } else {
                Span::raw("")
            };
            Row::new(vec![
                Cell::from(Line::from(vec![
                    Span::styled(
                        n.display_ssid().to_string(),
                        if n.ssid.is_some() {
                            Style::new().fg(Color::White)
                        } else {
                            Style::new().fg(Color::DarkGray).italic()
                        },
                    ),
                    deauth,
                ])),
                Cell::from(vendor).style(Style::new().fg(Color::Blue)),
                Cell::from(format_mac(&n.bssid)).style(Style::new().fg(Color::DarkGray)),
                Cell::from(n.channel.map_or("?".into(), |c| c.to_string())),
                Cell::from(format!("{:>4}", n.rssi)).style(Style::new().fg(signal_color(n.rssi))),
                Cell::from(signal_bar(n.rssi, 10)).style(Style::new().fg(signal_color(n.rssi))),
                Cell::from(n.frames.to_string()).style(Style::new().fg(Color::DarkGray)),
                Cell::from(age(n.age_ms(app.now_ms))).style(Style::new().fg(Color::DarkGray)),
            ])
        })
        .collect();

    let shown = rows.len();
    let header = Row::new(vec![
        "SSID", "VENDOR", "BSSID", "CH", "dBm", "SIGNAL", "FRAMES", "AGE",
    ])
    .style(Style::new().fg(Color::Black).bg(Color::Cyan).bold());

    let title = format!(
        " networks ({shown} shown, sorted by {}{}) ",
        app.sort.label(),
        if app.filter.is_empty() {
            String::new()
        } else {
            format!(", filter {:?}", app.filter)
        }
    );

    let table = Table::new(
        rows,
        [
            Constraint::Min(18),
            Constraint::Length(18),
            Constraint::Length(17),
            Constraint::Length(3),
            Constraint::Length(5),
            Constraint::Length(10),
            Constraint::Length(7),
            Constraint::Length(5),
        ],
    )
    .header(header)
    .block(Block::bordered().title(title));

    f.render_widget(table, area);
}

fn draw_clients(f: &mut Frame, area: Rect, app: &App) {
    let rows: Vec<Row> = app
        .dash
        .sorted_clients(&app.filter)
        .into_iter()
        .take(area.height.saturating_sub(3) as usize)
        .map(|c| {
            let known = if c.known_ssids.is_empty() {
                Span::styled(
                    "(broadcast only)",
                    Style::new().fg(Color::DarkGray).italic(),
                )
            } else {
                Span::styled(
                    c.known_ssids.iter().cloned().collect::<Vec<_>>().join(", "),
                    Style::new().fg(Color::Magenta),
                )
            };
            Row::new(vec![
                Cell::from(format_mac(&c.mac)),
                Cell::from(app.oui.describe(&c.mac)).style(Style::new().fg(Color::Blue)),
                Cell::from(format!("{:>4}", c.rssi)).style(Style::new().fg(signal_color(c.rssi))),
                Cell::from(c.probes.to_string()).style(Style::new().fg(Color::DarkGray)),
                Cell::from(Line::from(known)),
                Cell::from(age(c.age_ms(app.now_ms))).style(Style::new().fg(Color::DarkGray)),
            ])
        })
        .collect();

    let header = Row::new(vec![
        "DEVICE",
        "VENDOR",
        "dBm",
        "PROBES",
        "REMEMBERS",
        "AGE",
    ])
    .style(Style::new().fg(Color::Black).bg(Color::Magenta).bold());

    let table = Table::new(
        rows,
        [
            Constraint::Length(17),
            Constraint::Length(18),
            Constraint::Length(5),
            Constraint::Length(7),
            Constraint::Min(20),
            Constraint::Length(5),
        ],
    )
    .header(header)
    .block(Block::bordered().title(format!(" clients — {} seen ", app.dash.clients.len())));

    f.render_widget(table, area);
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    let text = if app.filtering {
        Line::from(vec![
            Span::styled(" filter: ", Style::new().bg(Color::Cyan).fg(Color::Black)),
            Span::raw(format!(" {}", app.filter)),
            Span::styled("_", Style::new().slow_blink()),
            Span::styled("   enter/esc to finish", Style::new().fg(Color::DarkGray)),
        ])
    } else {
        Line::from(Span::styled(
            format!(
                " q quit   s sort ({})   / filter   p pause   c clear   {} unparsed",
                app.sort.label(),
                app.dash.unparsed
            ),
            Style::new().fg(Color::DarkGray),
        ))
    };
    f.render_widget(Paragraph::new(text), area);
}

/// Exposed for the sort-cycling keybinding.
pub fn next_sort(k: SortKey) -> SortKey {
    k.next()
}

/// Only used to keep `Dashboard` in scope for rustdoc links.
#[allow(dead_code)]
fn _doc_anchor(_: &Dashboard, _: &Oui) {}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn populated_app() -> App {
        let mut dash = Dashboard::new();
        for line in [
            "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin",
            "B\t20:BE:CD:C9:98:96\t20:BE:CD:C9:98:96\t-83\t1\t<hidden>",
            "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\tHomeWiFi",
            "D\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin",
            "# up=42s seen=1234 mgmt=56 drop=7 sent=49",
        ] {
            dash.ingest(line, 1000);
        }
        App {
            dash,
            oui: Oui::empty(),
            sort: SortKey::Rssi,
            filter: String::new(),
            filtering: false,
            paused: false,
            now_ms: 5000,
            source_label: "test".into(),
        }
    }

    /// Layout maths is the classic source of TUI panics — a constraint that
    /// cannot be satisfied, or a subtraction that underflows on a small
    /// terminal. Render at sizes from generous to absurd.
    #[test]
    fn draws_at_any_terminal_size() {
        let app = populated_app();
        for (w, h) in [
            (200, 60),
            (120, 40),
            (80, 24),
            (60, 20),
            (40, 12),
            (20, 6),
            (8, 3),
        ] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| draw(f, &app))
                .unwrap_or_else(|e| panic!("draw failed at {w}x{h}: {e}"));
        }
    }

    #[test]
    fn draws_when_completely_empty() {
        let app = App {
            dash: Dashboard::new(),
            ..populated_app()
        };
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| draw(f, &app)).unwrap();
    }

    /// The rendered buffer should actually contain the data, not just avoid
    /// crashing.
    #[test]
    fn renders_network_names_and_counts() {
        let app = populated_app();
        let mut term = Terminal::new(TestBackend::new(160, 40)).unwrap();
        term.draw(|f| draw(f, &app)).unwrap();

        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();

        assert!(text.contains("Brighton Admin"), "SSID missing from render");
        assert!(text.contains("<hidden>"), "hidden network missing");
        assert!(text.contains("2 networks"), "network count missing");
        assert!(
            text.contains("HomeWiFi"),
            "client's remembered SSID missing"
        );
        assert!(text.contains("drop 7"), "firmware drop counter missing");
    }

    #[test]
    fn paused_and_filtering_states_render() {
        let mut app = populated_app();
        app.paused = true;
        app.filtering = true;
        app.filter = "gram".into();
        let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        term.draw(|f| draw(f, &app)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("PAUSED"));
        assert!(text.contains("filter"));
    }

    #[test]
    fn signal_bar_is_bounded_and_ordered() {
        assert_eq!(signal_bar(-30, 10).chars().count(), 10);
        assert_eq!(signal_bar(-200, 10).chars().count(), 10);
        assert_eq!(signal_bar(0, 10).chars().count(), 10);
        let strong = signal_bar(-35, 10).matches('█').count();
        let weak = signal_bar(-90, 10).matches('█').count();
        assert!(
            strong > weak,
            "stronger signal must fill more: {strong} vs {weak}"
        );
    }

    #[test]
    fn age_formats_by_magnitude() {
        assert_eq!(age(4_000), "4s");
        assert_eq!(age(120_000), "2m");
        assert_eq!(age(7_200_000), "2h");
    }
}
