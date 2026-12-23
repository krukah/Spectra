use ratatui::prelude::*;
use ratatui::widgets::{Block, Cell, Paragraph, Row, Table};

use crate::{Client, Network};

use super::App;
use crate::age::Age;
use crate::signal::Signal;

/// Drawing, kept thin: it is the one layer a test can't meaningfully assert on.
impl App {
    pub fn draw(&self, f: &mut Frame) {
        let [header, networks, clients, footer] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(9),
            Constraint::Length(1),
        ])
        .areas(f.area());
        self.draw_header(f, header);
        self.draw_networks(f, networks);
        self.draw_clients(f, clients);
        self.draw_footer(f, footer);
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let d = &self.dash();
        let mut spans = vec![
            Span::styled("Spectra", Style::new().fg(Color::Cyan).bold()),
            Span::raw("  "),
            Span::styled(self.source_label(), Style::new().fg(Color::DarkGray)),
            Span::raw("   "),
            Span::styled(format!("{} networks", d.networks().len()), Style::new().fg(Color::White).bold()),
            Span::raw("  "),
            Span::styled(format!("{} clients", d.clients().len()), Style::new().fg(Color::White).bold()),
        ];
        if let Some(s) = d.status() {
            // drop>0 means the firmware's writer fell behind, silently costing frames.
            let drop_color = if s.dropped() > 0 { Color::Yellow } else { Color::DarkGray };
            spans.push(Span::raw("   "));
            spans.push(Span::styled(
                format!("board up {}  seen {}  mgmt {}", Age::from(s.up_secs() * 1000), s.seen(), s.mgmt()),
                Style::new().fg(Color::DarkGray),
            ));
            spans.push(Span::raw("  "));
            spans.push(Span::styled(format!("drop {}", s.dropped()), Style::new().fg(drop_color)));
        }
        if self.paused() {
            spans.push(Span::raw("   "));
            spans.push(Span::styled(" PAUSED ", Style::new().bg(Color::Yellow).fg(Color::Black).bold()));
        }
        let channels = d.channels_seen();
        let ch_line = if channels.is_empty() {
            "no channels seen yet".to_string()
        } else {
            format!("channels: {}", channels.iter().map(ToString::to_string).collect::<Vec<_>>().join(" "))
        };
        let body = Text::from(vec![
            Line::from(spans),
            Line::from(Span::styled(ch_line, Style::new().fg(Color::DarkGray))),
        ]);
        f.render_widget(Paragraph::new(body).block(Block::bordered()), area);
    }

    fn network_row(&self, n: &Network) -> Row<'static> {
        let deauth = if n.deauths() > 0 {
            Span::styled(format!(" !{}", n.deauths()), Style::new().fg(Color::Red).bold())
        } else {
            Span::raw("")
        };
        let ssid_style = if n.ssid().is_some() {
            Style::new().fg(Color::White)
        } else {
            Style::new().fg(Color::DarkGray).italic()
        };
        let signal = Signal::from(n.rssi());
        Row::new(vec![
            Cell::from(Line::from(vec![Span::styled(n.display_ssid().to_string(), ssid_style), deauth])),
            Cell::from(self.oui().describe(&n.bssid())).style(Style::new().fg(Color::Blue)),
            Cell::from(n.bssid().to_string()).style(Style::new().fg(Color::DarkGray)),
            Cell::from(n.channel().map_or_else(|| "?".into(), |c| c.to_string())),
            Cell::from(format!("{:>4}", n.rssi())).style(Style::new().fg(signal.color())),
            Cell::from(signal.bar(10)).style(Style::new().fg(signal.color())),
            Cell::from(n.frames().to_string()).style(Style::new().fg(Color::DarkGray)),
            Cell::from(Age::from(n.age_ms(self.now_ms())).to_string()).style(Style::new().fg(Color::DarkGray)),
        ])
    }

    fn draw_networks(&self, f: &mut Frame, area: Rect) {
        let rows = self
            .dash()
            .sorted_networks(self.sort(), self.filter())
            .into_iter()
            .map(|n| self.network_row(n))
            .collect::<Vec<Row>>();
        let shown = rows.len();
        let header = Row::new(vec!["SSID", "VENDOR", "BSSID", "CH", "dBm", "SIGNAL", "FRAMES", "AGE"])
            .style(Style::new().fg(Color::Black).bg(Color::Cyan).bold());
        let filter = if self.filter().is_empty() {
            String::new()
        } else {
            format!(", filter {:?}", self.filter())
        };
        let title = format!(" networks ({shown} shown, sorted by {}{filter}) ", self.sort().label());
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

    fn client_row(&self, c: &Client) -> Row<'static> {
        let known_style = if c.known_ssids().is_empty() {
            Style::new().fg(Color::DarkGray).italic()
        } else {
            Style::new().fg(Color::Magenta)
        };
        Row::new(vec![
            Cell::from(c.mac().to_string()),
            Cell::from(self.oui().describe(&c.mac())).style(Style::new().fg(Color::Blue)),
            Cell::from(format!("{:>4}", c.rssi())).style(Style::new().fg(Signal::from(c.rssi()).color())),
            Cell::from(c.probes().to_string()).style(Style::new().fg(Color::DarkGray)),
            Cell::from(Line::from(Span::styled(c.remembers(), known_style))),
            Cell::from(Age::from(c.age_ms(self.now_ms())).to_string()).style(Style::new().fg(Color::DarkGray)),
        ])
    }

    fn draw_clients(&self, f: &mut Frame, area: Rect) {
        let rows = self
            .dash()
            .sorted_clients(self.filter())
            .into_iter()
            .take(usize::from(area.height.saturating_sub(3)))
            .map(|c| self.client_row(c))
            .collect::<Vec<Row>>();
        let header = Row::new(vec!["DEVICE", "VENDOR", "dBm", "PROBES", "REMEMBERS", "AGE"])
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
        .block(Block::bordered().title(format!(" clients — {} seen ", self.dash().clients().len())));
        f.render_widget(table, area);
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let text = if self.filtering() {
            Line::from(vec![
                Span::styled(" filter: ", Style::new().bg(Color::Cyan).fg(Color::Black)),
                Span::raw(format!(" {}", self.filter())),
                Span::styled("_", Style::new().slow_blink()),
                Span::styled("   enter/esc to finish", Style::new().fg(Color::DarkGray)),
            ])
        } else {
            Line::from(Span::styled(
                format!(
                    " q quit   s sort ({})   / filter   p pause   c clear   {} unparsed",
                    self.sort().label(),
                    self.dash().unparsed()
                ),
                Style::new().fg(Color::DarkGray),
            ))
        };
        f.render_widget(Paragraph::new(text), area);
    }
}
