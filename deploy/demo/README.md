# The public demo

https://loxli-demo.onrender.com/ runs loxli with an invented house, on the free plan of
[Render](https://render.com/).

- `/` is the web UI with the test house `web::tests::demo`. All visitors share it. nginx lets through
  what reads, and answers everything that writes with 405. The buttons to edit stay visible.
- `/tui/` is a new `loxli tui --demo` for each visitor: 15 minutes at most, five at a time.
- `/version` says which release it is.

It needs no password, no volume and no Miniserver. Keep it apart from any real house.

## Updates

Each release updates the demo (`.github/workflows/demo.yml`):

1. GitHub builds the image. The build starts the demo and tries its pages (`smoke.sh`).
2. The image goes to `ghcr.io/discostu105/loxli:demo`.
3. `publish.sh` commits to the branch `render-demo` which image to run. Render deploys that commit.
4. The workflow waits until `/version` says the new release, and fails if it does not.

To show another release, run *Actions › Demo › Run workflow* with its tag.

## Render does not deploy

Render follows the branch only if the service is connected to GitHub, and *Auto-Deploy* is on in its
settings. If you do not want to connect it, give the workflow the deploy hook: copy *Settings › Deploy Hook*
of the service in the Render dashboard, then run `gh secret set RENDER_DEPLOY_HOOK` and paste it.

## Try it on your computer

```bash
docker build -f deploy/demo/Dockerfile -t loxli-demo .
docker run --rm -p 127.0.0.1:10000:10000 loxli-demo
```

Then open http://127.0.0.1:10000/ and http://127.0.0.1:10000/tui/.
