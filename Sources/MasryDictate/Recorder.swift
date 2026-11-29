import AVFoundation

/// Records the default microphone to a 16 kHz mono WAV, the format the speech model expects.
@MainActor
final class Recorder {
    private var recorder: AVAudioRecorder?
    private var url: URL?

    func start() throws {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("masry-\(UUID().uuidString).wav")
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatLinearPCM,
            AVSampleRateKey: 16_000,
            AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false,
        ]
        let recorder = try AVAudioRecorder(url: url, settings: settings)
        recorder.isMeteringEnabled = true
        guard recorder.record() else { throw AppError("Microphone did not start") }
        self.recorder = recorder
        self.url = url
    }

    /// Current input loudness, 0 (silence) to 1 (loud speech).
    var level: Float {
        guard let recorder else { return 0 }
        recorder.updateMeters()
        let decibels = recorder.averagePower(forChannel: 0)
        return max(0, min(1, (decibels + 50) / 40))
    }

    /// Returns the recording, or nil when it was too short to hold speech.
    func stop() -> URL? {
        guard let recorder, let url else { return nil }
        let duration = recorder.currentTime
        recorder.stop()
        self.recorder = nil
        self.url = nil
        if duration < 0.4 {
            try? FileManager.default.removeItem(at: url)
            return nil
        }
        return url
    }
}
