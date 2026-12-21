import AVFoundation
import Foundation
import MasryKit
import Testing

private let allowed = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)
private let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().appending(path: "Sources")

private func source(_ path: String) throws -> String {
    try String(contentsOf: sources.appending(path: path), encoding: .utf8)
}

struct SettingsTests {
    @Test func bannerPrecedence() {
        var permissions = allowed
        permissions.accessibility = false
        permissions.microphone = .denied
        #expect(Banner(permissions: permissions, models: .failed, page: .general) == .accessibility)
        #expect(Banner(permissions: permissions, models: .failed, page: .models) == .accessibility)
        #expect(Banner(permissions: permissions, models: .failed, page: .permissions) == nil)
        permissions.accessibility = true
        #expect(Banner(permissions: permissions, models: .needsDownload, page: .models) == .microphone)
        #expect(Banner(permissions: allowed, models: .needsDownload, page: .general) == .noSpeechModel)
        #expect(Banner(permissions: allowed, models: .downloading(fraction: 0.5), page: .general) == .noSpeechModel)
        #expect(Banner(permissions: allowed, models: .needsDownload, page: .models) == nil)
        #expect(Banner(permissions: allowed, models: .failed, page: .general) == .speechLoadFailed)
        #expect(Banner(permissions: allowed, models: .failed, page: .models) == nil)
        #expect(Banner(permissions: allowed, models: .ready, page: .general) == nil)
        #expect(Banner.accessibility.opens == .permissions)
        #expect(Banner.speechLoadFailed.opens == .models)
    }

    @Test func microphoneStatusMapsToAllowedOrMissing() {
        #expect(MicrophoneAccess(.authorized) == .authorized)
        #expect(MicrophoneAccess(.notDetermined) == .notDetermined)
        #expect(MicrophoneAccess(.denied) == .denied)
        #expect(MicrophoneAccess(.restricted) == .denied)
        var permissions = allowed
        #expect(!permissions.missing)
        permissions.microphone = .notDetermined
        #expect(permissions.missing)
        permissions.microphone = MicrophoneAccess(.restricted)
        #expect(permissions.missing)
    }

    @Test func freeDiskIsMeasuredOnTheNearestExistingFolder() {
        let existing = FileManager.default.temporaryDirectory
        let missing = existing.appending(path: "MasryKitTests-\(UUID().uuidString)/Models")
        #expect(nearestExistingAncestor(of: missing).path == existing.standardizedFileURL.path)
        #expect(nearestExistingAncestor(of: existing).path == existing.standardizedFileURL.path)
    }

    @Test func retryEnablement() {
        #expect(!canRetry(download: true, downloading: true, dictationIdle: true, canSwitch: true, models: .ready))
        #expect(!canRetry(download: false, downloading: true, dictationIdle: true, canSwitch: true, models: .failed))
        #expect(!canRetry(download: true, downloading: false, dictationIdle: false, canSwitch: false, models: .ready))
        #expect(!canRetry(download: false, downloading: false, dictationIdle: false, canSwitch: false, models: .failed))
        #expect(!canRetry(download: false, downloading: false, dictationIdle: true, canSwitch: false, models: .loading))
        #expect(canRetry(download: false, downloading: false, dictationIdle: true, canSwitch: true, models: .ready))
        #expect(canRetry(download: false, downloading: false, dictationIdle: true, canSwitch: false, models: .failed))
        #expect(canRetry(
            download: true, downloading: false, dictationIdle: true, canSwitch: false, models: .needsDownload
        ))
    }

    @Test func launchMakesNoPermissionRequests() throws {
        let main = try source("MasryDictate/main.swift")
        let start = try #require(main.range(of: "func applicationDidFinishLaunching"))
        let end = try #require(main.range(of: "\n    }\n", range: start.upperBound..<main.endIndex))
        let launch = main[start.lowerBound..<end.upperBound]
        #expect(!launch.contains("requestAccess("))
        #expect(!launch.contains("AXIsProcessTrustedWithOptions("))
    }

    @Test func noAlertsOrBeepsInSources() throws {
        let files = try #require(FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil))
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        #expect(!files.isEmpty)
        for file in files {
            let text = try String(contentsOf: file, encoding: .utf8)
            for forbidden in ["NSAlert", "show(error:", "NSSound.beep"] {
                #expect(!text.contains(forbidden), "\(forbidden) in \(file.lastPathComponent)")
            }
        }
    }
}
