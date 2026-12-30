import AVFoundation
import CTinyASR
import zlib

struct TinyASRError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

/// TinyASR's Arabic model, run on the CPU by the tinyasr library.
final class TinyASR {
    /// The commit of the model repo that `files` are downloaded from.
    static let revision = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239"
    static let files = [recognizerFile, voiceActivityFile]
    static let recognizerFile = "models/ar.tzf.gz"
    private static let voiceActivityFile = "models/silero_vad.onnx.gz"

    private struct Word: Decodable {
        let text: String
    }

    private let models: OpaquePointer

    static func isComplete(_ directory: URL) -> Bool {
        files.allSatisfy { FileManager.default.fileExists(atPath: directory.appending(path: $0).path) }
    }

    /// Loads the model and runs it once on silence, so one that can't transcribe Arabic fails here.
    init(directory: URL) throws {
        let recognizer = try Self.gunzip(directory.appending(path: Self.recognizerFile))
        let voiceActivity = try Self.gunzip(directory.appending(path: Self.voiceActivityFile))
        models = try Self.create {
            tinyasr_load(recognizer, recognizer.count, voiceActivity, voiceActivity.count, $0, $1)
        }
        tinyasr_set_threads(models, 4)
        _ = try transcribe([Float](repeating: 0, count: 16_000))
    }

    deinit {
        tinyasr_free(models)
    }

    /// Transcribes a 16 kHz mono recording.
    func transcribe(_ audio: URL) throws -> String {
        let file = try AVAudioFile(forReading: audio, commonFormat: .pcmFormatFloat32, interleaved: false)
        let format = file.processingFormat
        guard format.sampleRate == 16_000 else {
            throw TinyASRError("The recording is at \(Int(format.sampleRate)) Hz instead of 16000 Hz")
        }
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 65_536)!
        var samples: [Float] = []
        while file.framePosition < file.length {
            try file.read(into: buffer)
            guard buffer.frameLength > 0 else { break }
            samples.append(
                contentsOf: UnsafeBufferPointer(start: buffer.floatChannelData![0], count: Int(buffer.frameLength)))
        }
        return try transcribe(samples)
    }

    private func transcribe(_ samples: [Float]) throws -> String {
        let file = try Self.create { tinyasr_file_new(models, "ar", 0, $0, $1) }
        defer { tinyasr_file_free(file) }
        tinyasr_file_push(file, samples, samples.count)
        tinyasr_file_finish(file)
        var words: [Word] = []
        while let piece = tinyasr_file_next(file) {
            words += try JSONDecoder().decode([Word].self, from: Data(String(cString: piece).utf8))
        }
        return words.map(\.text).joined(separator: " ")
    }

    /// The object `make` returns, or the reason it wrote into the buffer it was given when it returns NULL.
    private static func create(_ make: (UnsafeMutablePointer<CChar>, Int) -> OpaquePointer?) throws -> OpaquePointer {
        var reason = [CChar](repeating: 0, count: 512)
        return try reason.withUnsafeMutableBufferPointer { buffer in
            guard let object = make(buffer.baseAddress!, buffer.count) else {
                throw TinyASRError(String(cString: buffer.baseAddress!))
            }
            return object
        }
    }

    private static func gunzip(_ file: URL) throws -> [UInt8] {
        guard let stream = gzopen(file.path, "rb") else {
            throw TinyASRError("Couldn't open \(file.lastPathComponent)")
        }
        var bytes: [UInt8] = []
        var chunk = [UInt8](repeating: 0, count: 1 << 20)
        var count = gzread(stream, &chunk, UInt32(chunk.count))
        while count > 0 {
            bytes.append(contentsOf: chunk[..<Int(count)])
            count = gzread(stream, &chunk, UInt32(chunk.count))
        }
        let closed = gzclose(stream)
        guard count == 0, closed == Z_OK else {
            throw TinyASRError("\(file.lastPathComponent) is damaged")
        }
        return bytes
    }
}
