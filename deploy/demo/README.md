# loxli demo on Render

[Deploy the render-demo branch](https://render.com/deploy?repo=https://github.com/discostu105/loxli/tree/render-demo). Check that the plan says Free. The public service has two entry points.

- Open `/` for the bundled web UI and the original `web::tests::demo` fixture. It is shared. The proxy accepts GET and HEAD, plus read-only POST requests for the Source file list, language queries and the Changes check. Keep the temporary demo project disconnected from Git remotes and real Miniservers. Editing controls remain visible, but saves and other writes fail.
- Open `/tui/` for a new `loxli tui --demo` terminal. Use a keyboard. Sessions last up to 15 minutes, with five concurrent connections. Reload to reconnect.

The two fixtures run independently. Keep this service separate from any real installation. No credentials, real projects or volumes are required. The demo uses a test binary and is intended for evaluation. The build checks that the fixture starts and the proxy serves both pages and blocks POST.

To test locally from the repository root, run

```sh
docker build -f deploy/demo/Dockerfile -t loxli-demo .
docker run --rm -p 127.0.0.1:10000:10000 loxli-demo
```

Open http://127.0.0.1:10000/ and http://127.0.0.1:10000/tui/. Check that rooms load, navigation keys work, and two terminals navigate independently. Updates are manual. Redeploy this branch from the Render dashboard.
