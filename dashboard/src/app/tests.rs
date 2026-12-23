use super::App;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::{Dashboard, Oui};

impl App {
    fn populated() -> Self {
        let mut app = Self::new(Oui::empty(), "test".into());
        for line in [
            "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin",
            "B\t20:BE:CD:C9:98:96\t20:BE:CD:C9:98:96\t-83\t1\t<hidden>",
            "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\tHomeWiFi",
            "D\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin",
            "# up=42s seen=1234 mgmt=56 drop=7 sent=49",
        ] {
            app.dash.ingest(line, 1000);
        }
        app.now_ms = 5000;
        app
    }

    fn rendered(&self, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| self.draw(f))
            .unwrap_or_else(|e| panic!("draw failed at {w}x{h}: {e}"));
        term.backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }
}

/// Layout maths is the classic TUI panic: render at sizes from generous to absurd.
#[test]
fn draws_at_any_terminal_size() {
    let app = App::populated();
    for (w, h) in [(200, 60), (120, 40), (80, 24), (60, 20), (40, 12), (20, 6), (8, 3)] {
        app.rendered(w, h);
    }
}

#[test]
fn draws_when_completely_empty() {
    let app = App {
        dash: Dashboard::new(),
        ..App::populated()
    };
    app.rendered(80, 24);
}

#[test]
fn renders_network_names_and_counts() {
    let text = App::populated().rendered(160, 40);
    assert!(text.contains("Brighton Admin"), "SSID missing from render");
    assert!(text.contains("<hidden>"), "hidden network missing");
    assert!(text.contains("2 networks"), "network count missing");
    assert!(text.contains("HomeWiFi"), "client's remembered SSID missing");
    assert!(text.contains("drop 7"), "firmware drop counter missing");
}

#[test]
fn paused_and_filtering_states_render() {
    let mut app = App::populated();
    app.paused = true;
    app.filtering = true;
    app.filter = "gram".into();
    let text = app.rendered(120, 30);
    assert!(text.contains("PAUSED"));
    assert!(text.contains("filter"));
}
