import Foundation

/// The app's stored choices: speech model, translator and output language.
public final class Preferences {
    public static let arabic = "Egyptian Arabic (no translation)"
    private static let none = "none"
    private static let versionKey = "defaultsVersion"
    private static let speechKey = "speech"
    private static let translatorKey = "translator"
    private static let targetKey = "target"
    private static let launchedBeforeKey = "launchedBefore"
    private static let legacyHistoryKey = "history"
    private static let dictationKeyKey = "dictationKey"
    private static let dictionaryKey = "dictionary"

    /// The languages a translator can produce.
    public let languages: [String]
    private let defaults: UserDefaults

    public init(_ defaults: UserDefaults, languages: [String]) {
        self.defaults = defaults
        self.languages = languages
    }

    /// Upgrades the stored choices once: an existing install keeps translating (to English unless a language was
    /// chosen) with `firstDownloadedTranslator`, the translator it used to fall back to; a new install starts with
    /// Egyptian Arabic and no translator. The recent results older versions kept are dropped, on every launch.
    public func migrate(firstDownloadedTranslator: String?) {
        defaults.removeObject(forKey: Self.legacyHistoryKey)
        guard defaults.integer(forKey: Self.versionKey) < 2 else { return }
        let existing = speech != nil
        let stored = defaults.string(forKey: Self.targetKey)
        if stored != Self.arabic, !languages.contains(stored ?? "") {
            defaults.set(existing ? "English" : Self.arabic, forKey: Self.targetKey)
        }
        if defaults.string(forKey: Self.translatorKey) == nil {
            defaults.set(existing ? firstDownloadedTranslator ?? Self.none : Self.none, forKey: Self.translatorKey)
        }
        defaults.set(2, forKey: Self.versionKey)
    }

    /// Neither launched before nor upgraded from a version that had chosen a speech model.
    public var isFirstLaunch: Bool {
        !defaults.bool(forKey: Self.launchedBeforeKey) && speech == nil
    }

    public func markLaunched() {
        defaults.set(true, forKey: Self.launchedBeforeKey)
    }

    /// Repo id of the chosen speech model.
    public var speech: String? {
        get { defaults.string(forKey: Self.speechKey) }
        set { defaults.set(newValue, forKey: Self.speechKey) }
    }

    /// Repo id of the chosen translator; nil, stored as "none", means no translation.
    public var translator: String? {
        get { defaults.string(forKey: Self.translatorKey).flatMap { $0 == Self.none ? nil : $0 } }
        set { defaults.set(newValue ?? Self.none, forKey: Self.translatorKey) }
    }

    /// Stores no translator if `repo`, now deleted, is the chosen one, so a later download of it isn't loaded.
    public func forgetTranslator(_ repo: String) {
        if translator == repo { translator = nil }
    }

    /// The key held to dictate; right ⌘ unless another was chosen.
    public var dictationKey: DictationKey {
        get { defaults.string(forKey: Self.dictationKeyKey).flatMap(DictationKey.init) ?? .rightCommand }
        set { defaults.set(newValue.rawValue, forKey: Self.dictationKeyKey) }
    }

    /// The personal dictionary: each correct word with its misheard spellings.
    public var dictionary: [String: [String]] {
        get { defaults.dictionary(forKey: Self.dictionaryKey) as? [String: [String]] ?? [:] }
        set { defaults.set(newValue, forKey: Self.dictionaryKey) }
    }

    /// The stored output language; nil means Egyptian Arabic.
    public var target: String? {
        defaults.string(forKey: Self.targetKey).flatMap { languages.contains($0) ? $0 : nil }
    }

    /// The chosen translator if it is downloaded, else none.
    public func translatorToLoad(downloaded: Set<String>) -> String? {
        translator.flatMap { downloaded.contains($0) ? $0 : nil }
    }

    /// Stores `target` (nil meaning Egyptian Arabic), ignoring a translated language while no translator is in use.
    public func select(target: String?, translatorInUse: Bool) {
        guard target == nil || translatorInUse else { return }
        defaults.set(target ?? Self.arabic, forKey: Self.targetKey)
    }
}
