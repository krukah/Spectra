use super::waterfall::*;

#[test]
fn row_is_exactly_display_width() {
    let wf = Waterfall::new(64, false);
    let bins: Vec<f32> = (0..1024_u16).map(|i| -90.0 + f32::from(i % 50)).collect();
    assert_eq!(wf.render_row(&bins).chars().count(), 64);
}

/// Peak-hold reduction, not averaging: a single hot bin must survive.
#[test]
fn narrow_carrier_survives_reduction() {
    let mut bins = vec![-90.0f32; 1024];
    bins[500] = -10.0;
    let mut wf = Waterfall::new(32, false);
    wf.autoscale(&bins);
    let row = wf.render_row(&bins);
    assert!(row.chars().any(|c| c != ' ' && c != '.'), "carrier vanished: {row:?}");
}

#[test]
fn handles_empty_and_flat_input() {
    let mut wf = Waterfall::new(32, false);
    assert_eq!(wf.render_row(&[]), "");
    wf.autoscale(&[]);
    wf.autoscale(&[-50.0; 16]);
    assert_eq!(wf.render_row(&[-50.0; 16]).chars().count(), 32);
}

#[test]
fn axis_spans_the_sample_rate() {
    let wf = Waterfall::new(60, false);
    let a = wf.axis(2e6, 1.09e9);
    assert!(a.contains("1089.000"), "{a}");
    assert!(a.contains("1090.000 MHz"), "{a}");
    assert!(a.contains("1091.000"), "{a}");
}
