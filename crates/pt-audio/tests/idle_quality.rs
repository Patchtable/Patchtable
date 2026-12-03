//! Idle behaviour and sound quality of the engine (real-time path as on the device, but without a device).
use pt_audio::engine::Synth;

fn rms_peak(l: &[f32], r: &[f32]) -> (f32, f32) {
    let n = (l.len() + r.len()) as f32;
    let e: f32 = l.iter().chain(r.iter()).map(|v| v * v).sum();
    let pk = l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    ((e / n).sqrt(), pk)
}

fn render(syn: &mut Synth, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let n = (secs * 48000.0) as usize / 256 * 256;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) { syn.process(a, b); }
    (l, r)
}

#[test]
fn stopped_engine_ends_in_exact_silence_and_resumes() {
    let scene = pt_core::templates::build("techno").expect("Vorlage");
    let (mut syn, _sh) = Synth::standalone(48000.0);
    syn.set_realtime(true);
    pt_audio::pool::set_threads(1);
    syn.set_scene(&scene);
    syn.set_playing(true);
    let (l, r) = render(&mut syn, 4.0);
    let (_, pk) = rms_peak(&l, &r);
    assert!(pk > 0.05, "der Tisch klingt (Spitze {pk})");
    syn.set_playing(false);
    // reverb tails die away (up to ≈ 10 s), after that the output is exactly 0 and the master rests
    let _ = render(&mut syn, 25.0);
    let (l, r) = render(&mut syn, 2.0);
    let (rms, pk) = rms_peak(&l, &r);
    assert!(pk == 0.0 && rms == 0.0, "Leerlauf: Ausgabe exakt still (Spitze {pk})");
    // starts again: the note comes immediately, limited, finite
    syn.set_playing(true);
    let (l, r) = render(&mut syn, 3.0);
    let (rms, pk) = rms_peak(&l, &r);
    assert!(pk > 0.05 && pk <= 0.8913 + 1e-3 && rms.is_finite(), "nach dem Leerlauf spielt der Tisch wieder (Spitze {pk})");
}

#[test]
fn quality_levels_stay_close_in_level() {
    let scene = pt_core::templates::build("techno").expect("Vorlage");
    let mut res = vec![];
    for q in [2u8, 1, 0] {
        pt_audio::dsp::set_quality(q);
        let (mut syn, _sh) = Synth::standalone(48000.0);
        pt_audio::pool::set_threads(1);
        syn.set_scene(&scene);
        syn.set_playing(true);
        let _ = render(&mut syn, 2.0);
        let (l, r) = render(&mut syn, 8.0);
        assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()), "Qualität {q}: nur endliche Werte");
        res.push(rms_peak(&l, &r));
    }
    pt_audio::dsp::set_quality(2);
    let db = |a: f32, b: f32| 20.0 * (a / b).log10();
    for (i, q) in [1, 0].iter().enumerate() {
        let d = db(res[i + 1].0, res[0].0);
        assert!(d.abs() < 1.0, "Qualität {q}: Pegel weicht {d:.2} dB von Hoch ab");
        assert!(res[i + 1].1 <= 0.8913 + 1e-3, "Qualität {q}: Spitze unter der Decke");
    }
}
