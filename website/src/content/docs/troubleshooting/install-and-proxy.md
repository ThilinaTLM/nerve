---
title: Install and proxy problems
description: Configure corporate proxy or CA settings for installing and running Nerve.
sidebar:
  order: 2
---

`npx @nervekit/desktop` and `npx @nervekit/web` install the packages for your operating system and CPU from the npm registry. If that step fails behind a proxy, configure the proxy in your user-level npm or pnpm settings rather than in a repository `.npmrc`.

## Proxy and certificates

Nerve reads the usual variables from its environment:

```sh
export HTTPS_PROXY=http://proxy.example.com:8080
export HTTP_PROXY=$HTTPS_PROXY
export NO_PROXY=localhost,127.0.0.1,::1
export NODE_EXTRA_CA_CERTS=/path/to/corporate-ca.pem
```

Loopback addresses always bypass the proxy. Set `NODE_EXTRA_CA_CERTS` only for a real TLS-interception CA; the system's trust store is used already. Run with `NERVE_DEBUG_PROXY=1` for redacted diagnostics. Restart the daemon after changing these.

:::caution
Proxy URLs can contain credentials. Do not commit them or paste complete diagnostics into public issues.
:::

## Next steps

- [Platform problems](/troubleshooting/platform/)
- [Logs and diagnostics](/operations/diagnostics/)
