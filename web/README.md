# Evergreen website

Static landing page, browser playground, and interactive Learn course. No runtime npm dependencies or server API.

```sh
./verify.sh                       # or any build that leaves build/stage2
node web/build.mjs build/stage2
web/check.sh build/stage2 web/dist
python3 -m http.server 4173 --directory web/dist
```

Open http://localhost:4173. The separate [Learn page](http://localhost:4173/learn.html)
has two tracks: the course, twenty-three examples and exercises from a first program to induction,
and the esoteric track, thirteen lessons from `examples/esoteric` on types whose `where` is a piece of
mathematics. Both have progressive hints, solutions, per-lesson drafts and progress. The
[Showcase](http://localhost:4173/showcase.html) sets short whole programs beside a plain comparison
with Rust; each opens in the playground, and so does the broken version whose refusal it shows.

Code areas are highlighted by `public/highlight.js`, a tokenizer that follows the keyword groups and
spelling rules of `editor/tree-sitter-evergreen/queries/evergreen/highlights.scm`, and the editor is
checked as you type: about 400 ms after typing stops the same compiler runs without running the
program, and each refusal is underlined where the compiler places it, its line number marked and the
first message in the status bar. Both pages share the real compiler Worker, run/stop
controls, diagnostics, and resource limits. `web/check.sh` compiles every lesson's starter and
solution, every playground example and every showcase exhibit (with its broken version and its std
excerpt, which must still be the library's text), natively and with the page's own compiler, and
holds each to the output or the exact refusal the site shows.

Open http://localhost:4173. Node 22+ and a built Evergreen compiler are required for development.
The build compiles the compiler itself for `--machine wasm32 --platform wasm32-wasi` (with the
retrying, forking `fn main` of `compiler/main.evg` replaced by one attempt, and `evergreen get`
left out), writes the library bundle beside it as `evergreen-library.bin`, and copies the site and
root `logo.svg` into ignored `web/dist`. The SVG page bounds are cropped without changing the artwork.

The compiler runs in a module Worker. Each run creates a fresh compiler instance,
checks the source with Evergreen's verifier against the bundled standard library,
emits a wasm32-wasi module, then runs it. Both the compiler and the program run over the small
in-memory WASI of `public/wasi.js`. Source stays
in the browser; drafts use localStorage when available. No user code is evaluated
as JavaScript. The page reports trusted assumptions explicitly.

The browser limits source and console output to 100 KB each and terminates work
after 20 seconds. Stop terminates and replaces the Worker. Failed proofs never
produce a runnable module. Download saves the last compiled module for the current
source.

Serve `dist` as static assets. Rebuild before publishing so the compiler and examples stay in sync.

## Deploy to AWS

The CDK stack in `infra/` uses a private S3 bucket and a public CloudFront HTTPS
distribution with Origin Access Control. It uploads only `dist`, compresses
responses, and invalidates CloudFront after uploads. The default CloudFront
domain includes HTTPS; no custom domain, DNS zone, or certificate setup is needed.

Install Node 22+ (with npm), a built Evergreen compiler (build/stage2), and AWS CLI v2. Configure
your AWS CLI profile first, using `aws configure` or `aws configure sso` and
`aws sso login --profile your-profile` as appropriate. Then, from the repo root:

```sh
node web/deploy-aws.mjs --profile your-profile --region us-east-1
```

Omit `--profile` to use the default AWS credential chain. `AWS_PROFILE` and
`AWS_REGION` / `AWS_DEFAULT_REGION` are supported. The script checks the selected
account, builds and tests the site, installs locked CDK dependencies, bootstraps
CDK in that account/region, and deploys the `EvergreenWebsite` stack. CDK presents
IAM permission changes for approval. It prints `WebsiteUrl`, `BucketName`, and
`DistributionId` after deployment. Rerun the same command to publish updates.
Use `--stack-name AnotherName` for an independent site or `--skip-build` to use
an existing `dist` (tests still run). CloudFront deployment can take several minutes.

The selected identity needs permissions to bootstrap CDK and deploy CloudFormation,
S3, CloudFront, Lambda, and IAM resources. BucketDeployment uses a CDK-managed
Lambda to upload assets and invalidate the cache; the website itself has no server.
AWS storage, requests, data transfer, and deployment resources can incur charges.
Deleting the stack retains the website bucket and its contents; CDK bootstrap
resources also remain. Cleanup of retained buckets is manual and separate.

To inspect the generated infrastructure without deploying (after building):

```sh
cd web/infra
npm ci
npm run synth -- --no-lookups
```

No credentials or secrets are embedded in the site or committed by this setup.

### evergreenlang.net

From the repo root, publish to the existing site with:

```sh
make publish
```

This uses the current domain, hosted zone, `us-east-2`, and AWS SSO profile by
default. Run `make login` first if your session has expired. Node 22+ with npm,
a built Evergreen compiler (build/stage2), AWS CLI v2, and Make must be installed and on PATH.
Use `make help` to see build, test, and local preview targets. Settings can be
overridden, for example `make publish AWS_PROFILE=another-profile` or
`make website-serve PORT=4174`. If Node is elsewhere, set `NODE=/path/to/node`.

Deploy the registered domain using its existing public Route 53 hosted zone:

```sh
node web/deploy-aws.mjs --profile AdministratorAccess-388944274979 \
  --region us-east-2 --domain evergreenlang.net \
  --hosted-zone-id Z0305075324IKXGPI7RJN
```

This adds an ACM certificate with automatic DNS validation and apex A/AAAA alias
records. The website bucket and deployment resources use the selected region;
a separate `EvergreenWebsiteCertificate` stack uses `us-east-1` because CloudFront
requires its ACM certificate there. The script bootstraps both regions and deploys
the stacks in dependency order. Keep these domain flags on subsequent deployments so CDK
retains the certificate, aliases, and DNS records. Existing NS, SOA, mail, and
unrelated DNS records are preserved. The domain's registered nameservers must
point to this hosted zone; certificate issuance and DNS propagation can take time.
