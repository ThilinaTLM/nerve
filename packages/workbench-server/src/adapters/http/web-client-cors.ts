import type { MiddlewareHandler } from "hono";
import { isWebClientOrigin } from "../../domains/access/web-client-origins.js";

/**
 * Lets a web client from another origin read API replies. Never allows
 * credentials: those pages authenticate with a bearer, not with cookies.
 */
export const webClientCors: MiddlewareHandler = async (c, next) => {
  const origin = c.req.header("origin");
  if (!origin || !isWebClientOrigin(origin)) return next();
  const headers = {
    "access-control-allow-origin": origin,
    "access-control-expose-headers": "*",
  };
  if (
    c.req.method === "OPTIONS" &&
    c.req.header("access-control-request-method")
  ) {
    return c.body(null, 204, {
      ...headers,
      "access-control-allow-methods": "GET, POST, PUT, PATCH, DELETE",
      // `*` does not cover Authorization.
      "access-control-allow-headers": "authorization, *",
      "access-control-max-age": "600",
      vary: "origin",
    });
  }
  await next();
  for (const [name, value] of Object.entries(headers)) c.header(name, value);
  c.header("vary", "origin", { append: true });
};
