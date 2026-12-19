#!/usr/bin/env python3
"""Run the real judgement-analysis browser smoke from the repository root.

The implementation lives with the feature's smoke test so this recovery entry
point reuses its Playwright flow, assertions, and server/temp-directory cleanup.
"""

from __future__ import annotations

import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from tools.judgement_analysis.smoke import main as run_smoke


if __name__ == "__main__":
    run_smoke()
