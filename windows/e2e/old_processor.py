"""Runs the app on a processor without AVX, emulated by Intel's SDE: python old_processor.py EXE SDE OUTPUT_FOLDER"""

import subprocess
import sys
from pathlib import Path

from run import (
    MODEL, MODEL_ACTION, MODEL_DETAIL, MODELS_PAGE, NANO, NILE_4B_4_BIT, NILE_4B_8_BIT, NILE_12B,
    SETTINGS_TITLE, TINYASR, TRANSCRIBE_2, TRANSCRIBE_ARABIC, Desktop, find_dialog, passed, require, user32, wait_for,
)

UNSUPPORTED = "Needs a processor with AVX2, which this PC doesn't have."


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    exe, sde, output = map(Path, sys.argv[1:])
    subprocess.Popen([sde, "-nhm", "--", exe])
    wait_for(lambda: find_dialog(SETTINGS_TITLE), 180, "the emulated app did not open Settings")
    desktop = Desktop(None, None, output)
    desktop.wait_for_page(MODELS_PAGE)
    for model in (NANO, TRANSCRIBE_2, TRANSCRIBE_ARABIC, NILE_12B, NILE_4B_8_BIT, NILE_4B_4_BIT):
        detail = desktop.model_text(model, MODEL_DETAIL)
        require(detail == UNSUPPORTED, f"the row of {model.id} says {detail!r}")
        require(not user32.IsWindowEnabled(desktop.model_control(model, MODEL_ACTION)), f"{model.id} can be downloaded")
    desktop.screenshot("settings-models-without-avx2")
    passed("processor without AVX2", f"the app started, and the rows of six models say {UNSUPPORTED!r}")

    desktop.click_model(TINYASR, MODEL_ACTION)
    statuses = desktop.wait_until_ready(600)
    require(MODEL.exists(), "TinyASR was not downloaded")
    passed("TinyASR without AVX2", f"downloaded, and ready after {statuses}")
    subprocess.run([exe, "--quit"], check=True, timeout=60)


if __name__ == "__main__":
    main()
