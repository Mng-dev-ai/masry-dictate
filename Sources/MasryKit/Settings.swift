import AVFoundation

public enum SettingsPage: Hashable, Sendable {
    case general
    case models
    case dictionary
    case history
    case permissions
}

extension MicrophoneAccess {
    /// Anything but authorized counts as not allowed; only "not determined" can still be asked for.
    public init(_ status: AVAuthorizationStatus) {
        self = switch status {
        case .authorized: .authorized
        case .notDetermined: .notDetermined
        default: .denied
        }
    }
}

/// `url`, or its closest ancestor that exists, so a volume can be measured before the app's folder is created.
public func nearestExistingAncestor(of url: URL) -> URL {
    var url = url.standardizedFileURL
    while !FileManager.default.fileExists(atPath: url.path), url.pathComponents.count > 1 {
        url.deleteLastPathComponent()
    }
    return url
}

/// Whether a model row's Retry can be clicked: never while a download runs or dictation is in progress; a load also
/// needs the models switchable, unless it retries the speech model that failed to load.
public func canRetry(download: Bool, downloading: Bool, dictationIdle: Bool, canSwitch: Bool, models: ModelStatus)
    -> Bool
{
    guard !downloading, dictationIdle else { return false }
    return download || canSwitch || models == .failed
}

/// The two macOS permissions dictation needs.
public struct Permissions: Equatable, Sendable {
    public var microphone: MicrophoneAccess
    public var accessibility: Bool
    /// Accessibility went from not allowed to allowed while the app was running.
    public var accessibilityGrantedThisSession: Bool

    public init(microphone: MicrophoneAccess, accessibility: Bool, accessibilityGrantedThisSession: Bool) {
        self.microphone = microphone
        self.accessibility = accessibility
        self.accessibilityGrantedThisSession = accessibilityGrantedThisSession
    }

    public var missing: Bool { microphone != .authorized || !accessibility }
}

/// The notice at the top of a Settings page about what keeps dictation from starting.
public enum Banner: Equatable, Sendable {
    case accessibility
    case microphone
    case noSpeechModel
    case speechLoadFailed

    /// The first that applies on `page`: permissions (not on Permissions itself), then the speech model (not on
    /// Models, which shows it in place).
    public init?(permissions: Permissions, models: ModelStatus, page: SettingsPage) {
        guard page != .permissions else { return nil }
        if !permissions.accessibility {
            self = .accessibility
        } else if permissions.microphone != .authorized {
            self = .microphone
        } else if page == .models {
            return nil
        } else {
            switch models {
            case .needsDownload, .downloading: self = .noSpeechModel
            case .failed: self = .speechLoadFailed
            case .loading, .ready: return nil
            }
        }
    }

    public var text: String {
        switch self {
        case .accessibility: "Accessibility is not allowed yet. Dictation can't start without it."
        case .microphone: "Microphone access is not allowed yet. Dictation can't start without it."
        case .noSpeechModel: "No speech model is downloaded yet. Dictation can't start without one."
        case .speechLoadFailed: "The speech model failed to load."
        }
    }

    public var opens: SettingsPage {
        switch self {
        case .accessibility, .microphone: .permissions
        case .noSpeechModel, .speechLoadFailed: .models
        }
    }
}
