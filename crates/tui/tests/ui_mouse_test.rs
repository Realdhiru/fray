use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{buffer::Buffer, layout::Rect};

use fray_core::audio::encode::OutputFormat;
use fray_core::audio::playback::{render_custom_mix, MixerTrack};
use fray_tui::screens::home::{HomeAction, HomeScreen};
use fray_tui::screens::preview::{PreviewAction, PreviewScreen};
use fray_tui::screens::save::{SaveAction, SaveScreen};
use fray_tui::theme::Theme;

#[test]
fn test_home_render_and_buttons() {
    let mut home = HomeScreen::new();
    let theme = Theme::new();
    let area = Rect::new(0, 0, 110, 32);
    let mut buf = Buffer::empty(area);

    home.input = "no. no. no. NAOKO GUSHIMA".to_string();
    home.cursor_idx = home.input.len();
    home.render(area, &mut buf, &theme, 0);

    // Find "[ ▶ Separate Instruments → ]" or "▶ Separate" text on screen and click it
    let mut found_pos = None;
    for y in 0..area.height {
        let row: String = (0..area.width)
            .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
            .collect();
        if let Some(col) = row.find("Separate Instruments") {
            found_pos = Some((col as u16 + 2, y));
            break;
        }
    }
    let (cx, cy) = found_pos.expect("Separate button should render on HomeScreen");

    let act = home.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: cx,
        row: cy,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(act, HomeAction::Submit { .. }));
}

#[test]
fn test_preview_render_and_mouse_actions() {
    let stems = vec![
        MixerTrack::new("vocals", vec![vec![0.5; 100], vec![0.5; 100]]),
        MixerTrack::new("drums", vec![vec![0.25; 100], vec![0.25; 100]]),
        MixerTrack::new("bass", vec![vec![0.25; 100], vec![0.25; 100]]),
    ];
    let orig = Some(MixerTrack::new("original_mix", vec![vec![1.0; 100], vec![1.0; 100]]));
    let mut screen = PreviewScreen::new(stems, orig, 44100, None);
    let theme = Theme::new();
    let area = Rect::new(0, 0, 110, 30);
    let mut buf = Buffer::empty(area);

    screen.render(area, &mut buf, &theme, 0);

    // Verify clicking Export button works
    let mut export_pos = None;
    for y in 0..area.height {
        let row: String = (0..area.width)
            .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
            .collect();
        if let Some(col) = row.find("Export Stems") {
            export_pos = Some((col as u16 + 2, y));
            break;
        }
    }
    let (ex, ey) = export_pos.expect("Export button should render in PreviewScreen");
    let act = screen.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: ex,
        row: ey,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(act, PreviewAction::ProceedToSave);
}

#[test]
fn test_save_custom_mix_rendering_and_click() {
    let mut vocals = MixerTrack::new("vocals", vec![vec![0.6; 10], vec![0.6; 10]]);
    vocals.muted = true; // Mute vocals
    let mut bass = MixerTrack::new("bass", vec![vec![0.4; 10], vec![0.4; 10]]);
    bass.gain = 1.5; // Boost bass 150%

    let mixed = render_custom_mix(&[vocals.clone(), bass.clone()]);
    assert!((mixed[0][0] - 0.6).abs() < 1e-5);

    let mut save = SaveScreen::new(vec![vocals, bass], 44100, false);
    let theme = Theme::new();
    let area = Rect::new(0, 0, 110, 32);
    let mut buf = Buffer::empty(area);
    save.render(area, &mut buf, &theme);

    // Click WAV 24-bit format pill
    let mut wav_pos = None;
    for y in 0..area.height {
        let row: String = (0..area.width)
            .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
            .collect();
        if let Some(col) = row.find("WAV 24-bit") {
            wav_pos = Some((col as u16 + 2, y));
            break;
        }
    }
    let (wx, wy) = wav_pos.expect("WAV 24-bit button should render in SaveScreen");
    let _ = save.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: wx,
        row: wy,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(save.format, OutputFormat::Wav24);

    // Pressing Enter emits Export with custom_mix enabled
    let act = save.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(
        act,
        SaveAction::Export {
            export_custom_mix: true,
            format: OutputFormat::Wav24,
            ..
        }
    ));
}
