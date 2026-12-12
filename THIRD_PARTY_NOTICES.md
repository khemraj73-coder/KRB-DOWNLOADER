# Third-party notices

Phase 1 runtime uses only Python standard library (PSF License). Development/build dependencies are not shipped with the application.

| Component | Licence | Source | Purpose |
|---|---|---|---|
| Python standard library | PSF | https://docs.python.org/3/license.html | HTTP, threading, JSON, SQLite, CLI |
| pytest | MIT | https://github.com/pytest-dev/pytest | Test runner (development only) |
| Ruff | MIT | https://github.com/astral-sh/ruff | Linting (development only) |
| setuptools | MIT | https://github.com/pypa/setuptools | Build backend |
| CustomTkinter | MIT | https://github.com/TomSchimansky/CustomTkinter | Optional desktop UI |
| darkdetect | BSD-3-Clause | https://github.com/albertosottile/darkdetect | Optional GUI appearance detection dependency |
| cx-Freeze | PSF | https://github.com/marcelotduarte/cx_Freeze | Windows application packaging (build only) |

Future runtime dependencies, fonts and icon sets must use MIT, BSD, Apache-2.0, PSF, ISC or OFL licences and be listed here. CI checks declared dependency notices; transitive and bundled assets still need human review.
