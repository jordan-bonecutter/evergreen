# evergreen

The HttpArena entry for Evergreen, as it would sit in `frameworks/evergreen/` of the contest's
repository. `app/` is a copy of `examples/http_arena/*.evg` from the Evergreen repository; the
compiler carries its standard library, so one pinned compiler binary builds it.

It is an **engine**: the HTTP server is Evergreen's own `std::http`, not an established
framework. It answers the plain HTTP/1.1 profiles listed in `meta.json`. It has no TLS listener
(`json-tls`, `8gbit`), does not answer `POST /json`, and has not been run with a million
connections, so those profiles are not listed.

Not submitted. Before it can be: a public repository and a pinned compiler release to fill the
three `FILL_IN` values of the `Dockerfile` and `repo` in `meta.json`.
