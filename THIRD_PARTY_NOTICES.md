# Third-party notices

The core engine uses only the Python standard library (PSF License). CustomTkinter and darkdetect are optional GUI runtime dependencies; cx_Freeze is build-only. Development/build dependencies are not part of the source-only CLI install.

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
