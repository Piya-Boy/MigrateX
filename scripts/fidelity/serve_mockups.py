"""Serve design/mockups on 127.0.0.1 so a browser can render them (design/fidelity/README.md).

The mockups load `./support.js` (the design canvas runtime) and the shared stylesheet as
`/_blob/481e2c95a8e13334effbde3bb59824e5`. This server maps the stylesheet to
`design/mockups/shared.css`, the brand image blob to `Icon.png` (byte-identical), and
`support.js` to the runtime file given on the command line.
The runtime is not in the repository: get it with the artifacts `read_file` tool from the
owner's "MigrateX Desktop UI" artifact, path `artifact-type/dc-runtime.js`.

Usage: python -I scripts/fidelity/serve_mockups.py <dc-runtime.js> [port] [extra-dir]

`extra-dir`, if given, is served too: put probe pages there, never in design/mockups.
"""

import http.server
import pathlib
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
MOCKUPS = REPO / "design" / "mockups"
STYLESHEET_PATH = "/_blob/481e2c95a8e13334effbde3bb59824e5"
LOGO_PATH = "/_blob/142d91e71307dd2acfe0c1a7a80faa8f"


def main() -> None:
    runtime = pathlib.Path(sys.argv[1]).resolve()
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 8765
    extra = pathlib.Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else None
    fixed = {
        STYLESHEET_PATH: (MOCKUPS / "shared.css", "text/css"),
        LOGO_PATH: (REPO / "Icon.png", "image/png"),
        "/support.js": (runtime, "text/javascript"),
    }

    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(MOCKUPS), **kwargs)

        def do_GET(self) -> None:
            path = self.path.split("?", 1)[0]
            if path in fixed:
                self.send_file(*fixed[path])
                return
            if extra is not None:
                candidate = (extra / path.lstrip("/")).resolve()
                if candidate.is_file() and extra in candidate.parents:
                    self.send_file(candidate, self.guess_type(str(candidate)))
                    return
            super().do_GET()

        def send_file(self, file: pathlib.Path, content_type: str) -> None:
            data = file.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, *args) -> None:
            pass

    http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


if __name__ == "__main__":
    main()
