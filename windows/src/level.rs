/// Loudness of `samples`, 0 (silence) to 1 (loud speech).
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mean_square = samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32;
    let decibels = 10.0 * mean_square.log10();
    ((decibels + 50.0) / 40.0).clamp(0.0, 1.0)
}
