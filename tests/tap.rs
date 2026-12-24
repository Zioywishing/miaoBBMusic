use lim_host::{
    HeadlessHost, HostDriver, PlatformSettings, ViewMetrics,
    lim_input::{PointerData, PointerKind, PointerPhase},
};
use lim_ui_core::ViewportId;
use starter::App;

#[test]
fn tap_updates_counter_and_releases_slots() {
    let vp = ViewportId(0);
    let metrics = ViewMetrics::new([400, 600], 1.);
    let mut host = HeadlessHost::new(vp, metrics, 2).unwrap();
    let mut driver = HostDriver::new(vp, App::default());
    driver
        .attach_view(host.view_token(), metrics, &PlatformSettings::default())
        .unwrap();
    let bg = driver.background();
    let mut render = |driver: &mut HostDriver<App>| {
        driver.step_frame(1. / 60.).unwrap();
        host.draw_frame(driver.engine_mut(), bg).unwrap();
        host.read_presented_rgba().unwrap()
    };
    let initial = render(&mut driver);
    assert_eq!(initial, render(&mut driver));
    for (i, phase) in [PointerPhase::Down, PointerPhase::Up]
        .into_iter()
        .enumerate()
    {
        driver
            .push_pointer_data(PointerData::new(
                40_000_000 + i as u64 * 10_000_000,
                1,
                1,
                PointerKind::Touch,
                phase,
                [200., 384.],
                u64::from(i == 0),
            ))
            .unwrap();
    }
    let tapped = render(&mut driver);
    assert!(initial[360 * 1600..408 * 1600] != tapped[360 * 1600..408 * 1600]);
    assert_eq!(initial[..360 * 1600], tapped[..360 * 1600]);
    driver
        .on_event(lim_host::HostEvent::CloseRequested)
        .unwrap();
    assert_eq!(driver.engine().slot_count(), 0);
}
