use super::super::signal::*;
use ratatui::style::Color;

#[test]
fn signal_bar_is_bounded_and_ordered() {
    assert_eq!(Signal::from(-30).bar(10).chars().count(), 10);
    assert_eq!(Signal::from(-200).bar(10).chars().count(), 10);
    assert_eq!(Signal::from(0).bar(10).chars().count(), 10);
    let strong = Signal::from(-35).bar(10).matches('█').count();
    let weak = Signal::from(-90).bar(10).matches('█').count();
    assert!(strong > weak, "stronger signal must fill more: {strong} vs {weak}");
}

#[test]
fn colour_steps_down_with_strength() {
    assert_eq!(Signal::from(-40).color(), Color::Green);
    assert_eq!(Signal::from(-60).color(), Color::Yellow);
    assert_eq!(Signal::from(-80).color(), Color::LightRed);
    assert_eq!(Signal::from(-90).color(), Color::DarkGray);
}
