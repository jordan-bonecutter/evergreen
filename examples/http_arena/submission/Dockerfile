FROM ubuntu:24.04 AS build
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
ARG EVERGREEN=FILL_IN_VERSION
ARG EVERGREEN_SHA256=FILL_IN_SHA256
ARG EVERGREEN_URL=FILL_IN_RELEASE_URL
RUN curl -fsSL -o /usr/local/bin/evg "$EVERGREEN_URL" \
    && echo "$EVERGREEN_SHA256  /usr/local/bin/evg" | sha256sum -c - \
    && chmod +x /usr/local/bin/evg
WORKDIR /src
COPY app app
RUN cd app && evg . --machine x86_64/v3/aes -o /arena

FROM ubuntu:24.04
COPY --from=build /arena /arena
EXPOSE 8080 8081
ENTRYPOINT ["/arena"]
