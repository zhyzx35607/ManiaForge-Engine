"""兼容入口：继续使用旧命令启动新的输入偏移校准页。"""

from pathlib import Path
from runpy import run_path


if __name__ == "__main__":
    calibration = Path(__file__).resolve().parents[1] / "input_calibration" / "serve.py"
    run_path(str(calibration), run_name="__main__")
