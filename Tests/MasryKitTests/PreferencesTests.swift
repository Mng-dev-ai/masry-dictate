import Foundation
import MasryKit
import Testing

private let languages = ["English", "French", "German", "Spanish", "Italian", "Portuguese", "Japanese"]
private let nano = "nativ-community/cohere-transcribe-2.0-nano-8bit"
private let nileChat = "Mng-dev-ai/Nile-Chat-4B-MLX-4bit"

/// Each test gets a throwaway defaults domain, a plist in the temporary directory.
final class PreferencesTests {
    private let defaults = UserDefaults(
        suiteName: FileManager.default.temporaryDirectory.appending(path: "MasryKitTests-\(UUID().uuidString)").path
    )!

    private func preferences() -> Preferences {
        Preferences(defaults, languages: languages)
    }

    @Test func legacyHistoryIsDroppedEvenAfterTheMigration() {
        defaults.set(2, forKey: "defaultsVersion")
        defaults.set(["أهلا", "hello"], forKey: "history")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(defaults.object(forKey: "history") == nil)
    }

    @Test func dictationKeyDefaultsToRightCommandAndIsStored() {
        #expect(preferences().dictationKey == .rightCommand)
        preferences().dictationKey = .fn
        #expect(defaults.string(forKey: "dictationKey") == "fn")
        #expect(preferences().dictationKey == .fn)
    }

    @Test func dictionaryIsStored() {
        let dictionary = ["AgentRove": ["ايجنت روف", "اجنت روف"], "C++": []]
        preferences().dictionary = dictionary
        #expect(preferences().dictionary == dictionary)
    }

    @Test func newInstallStartsWithArabicAndNoTranslator() {
        preferences().migrate(firstDownloadedTranslator: nileChat)
        #expect(defaults.string(forKey: "target") == Preferences.arabic)
        #expect(defaults.string(forKey: "translator") == "none")
        #expect(preferences().target == nil)
    }

    @Test func existingInstallWithoutTargetTranslatesToEnglish() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(defaults.string(forKey: "target") == "English")
    }

    @Test(arguments: ["French", "Japanese", Preferences.arabic])
    func validStoredTargetIsKept(target: String) {
        defaults.set(nano, forKey: "speech")
        defaults.set(target, forKey: "target")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(defaults.string(forKey: "target") == target)
    }

    @Test func storedTargetWithoutSpeechIsKept() {
        defaults.set("French", forKey: "target")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(defaults.string(forKey: "target") == "French")
    }

    @Test func unsetTranslatorIsResolvedOnceAndStored() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nileChat)
        #expect(defaults.string(forKey: "translator") == nileChat)

        defaults.removeObject(forKey: "translator")
        defaults.removeObject(forKey: "target")
        preferences().migrate(firstDownloadedTranslator: nileChat)
        #expect(defaults.string(forKey: "translator") == nil)
        #expect(defaults.string(forKey: "target") == nil)
    }

    @Test func existingInstallWithNothingDownloadedStoresNone() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(defaults.string(forKey: "translator") == "none")
    }

    @Test func deletingTheActiveTranslatorStoresNoneAndARelaunchLoadsNone() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nileChat)
        #expect(preferences().translatorToLoad(downloaded: [nileChat]) == nileChat)
        preferences().translator = nil
        #expect(defaults.string(forKey: "translator") == "none")
        #expect(preferences().translatorToLoad(downloaded: [nano, nileChat]) == nil)
    }

    @Test func deletingTheStoredTranslatorForgetsItEvenIfItWasNotLoaded() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nileChat)
        preferences().forgetTranslator(nano)
        #expect(preferences().translator == nileChat)
        preferences().forgetTranslator(nileChat)
        #expect(defaults.string(forKey: "translator") == "none")
        #expect(preferences().translatorToLoad(downloaded: [nano, nileChat]) == nil)
    }

    @Test func downloadingATranslatorDoesNotSelectIt() {
        defaults.set(nano, forKey: "speech")
        preferences().migrate(firstDownloadedTranslator: nil)
        #expect(preferences().translatorToLoad(downloaded: [nano, nileChat]) == nil)
    }

    @Test func translatedLanguageIsIgnoredWithoutATranslator() {
        preferences().migrate(firstDownloadedTranslator: nil)
        preferences().select(target: "French", translatorInUse: false)
        #expect(preferences().target == nil)
        preferences().select(target: "French", translatorInUse: true)
        #expect(preferences().target == "French")
        preferences().select(target: "German", translatorInUse: false)
        #expect(preferences().target == "French")
        preferences().select(target: nil, translatorInUse: false)
        #expect(preferences().target == nil)
    }

    @Test func firstLaunchIsDetectedOnce() {
        #expect(preferences().isFirstLaunch)
        preferences().markLaunched()
        #expect(!preferences().isFirstLaunch)
        defaults.removeObject(forKey: "launchedBefore")
        defaults.set(nano, forKey: "speech")
        #expect(!preferences().isFirstLaunch)
    }
}
