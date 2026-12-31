"""Uses the models that run.py doesn't, on a Windows desktop: python models.py INSTALLER CLIPS_FOLDER OUTPUT_FOLDER

Each one is downloaded in the installed app, used for dictation, timed, and deleted to make room for the next.
"""

import shutil
import subprocess

from run import (
    ARABIC_ONLY, EXE, LOCAL, MODEL_ACTION, MODEL_STATE, MODELS_PAGE, NILE_12B, NILE_4B_8_BIT, NO_TRANSLATOR,
    TRANSCRIBE_2, TRANSCRIBE_ARABIC, WEATHER, Desktop, main, passed, peak_memory, require,
)

# Cohere's larger models write this word without the hamza that Piper was given.
SCHOOL = "ذهب الولد الى المدرسة في الصباح"
SCHOOL_ENGLISH = ["boy", "school", "morning"]
DOWNLOAD_MINUTES = 45


class ModelsDesktop(Desktop):
    def run(self):
        self.install("install.log")
        subprocess.Popen([EXE])
        self.wait_for_page(MODELS_PAGE)
        self.show_free_disk("at the start")
        self.open_notepad()

        self.download(TRANSCRIBE_2)
        self.wait_until_ready(180)
        self.measure(TRANSCRIBE_2)

        self.download(TRANSCRIBE_ARABIC)
        self.select_model(TRANSCRIBE_ARABIC)
        self.delete_model(TRANSCRIBE_2)
        self.measure(TRANSCRIBE_ARABIC)

        self.accept_terms(NILE_4B_8_BIT)
        self.finish_download(NILE_4B_8_BIT, DOWNLOAD_MINUTES)
        self.use_translator(NILE_4B_8_BIT)
        self.delete_model(NILE_4B_8_BIT)
        require(self.model_text(NO_TRANSLATOR, MODEL_STATE) == "In use", "deleting the translator did not select Arabic only")
        passed("translator in use deleted", "Arabic only is in use")

        self.download(NILE_12B)
        self.use_translator(NILE_12B)
        self.screenshot("settings-models-12b")
        self.delete_model(NILE_12B)
        self.show_free_disk("at the end")

    def show_free_disk(self, when):
        passed(f"free disk {when}", f"{shutil.disk_usage(LOCAL).free / 2**30:.1f} GB")

    def download(self, model):
        self.open_settings(MODELS_PAGE)
        self.show_free_disk(f"before {model.id}")
        self.click_model(model, MODEL_ACTION)
        self.finish_download(model, DOWNLOAD_MINUTES)

    def use_translator(self, translator):
        seconds = self.select_model(translator)
        passed(f"{translator.id} selected", f"ready after {seconds:.1f} s")
        self.choose_output("English")
        self.measure(TRANSCRIBE_ARABIC, translator)
        self.choose_output(ARABIC_ONLY)
        self.open_settings(MODELS_PAGE)

    def measure(self, speech, translator=None):
        """Restarts the app, so its peak memory is that of these models, and times dictations."""
        subprocess.run([EXE, "--quit"], check=True, timeout=15)
        self.launch(180, "--login")
        if translator:
            self.time_dictations(speech, "school", *SCHOOL_ENGLISH, translator=translator)
        else:
            self.time_dictations(speech, "school", SCHOOL)
            self.time_dictations(speech, "weather", WEATHER)
        passed(f"MEMORY {speech.id} + {translator.id if translator else None}", peak_memory())
        self.open_settings(MODELS_PAGE)


if __name__ == "__main__":
    main(ModelsDesktop)
