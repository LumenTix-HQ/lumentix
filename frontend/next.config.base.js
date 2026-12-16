// Event and sponsor logos are the only remote images next/image should fetch.
// Deployments extend the list with NEXT_PUBLIC_IMAGE_HOSTS (comma separated);
// the default covers the Unsplash placeholders used by the category pages.
const DEFAULT_IMAGE_HOSTS = ["images.unsplash.com"];

function getAllowedImageHosts(env = process.env) {
  const configured = (env.NEXT_PUBLIC_IMAGE_HOSTS ?? "")
    .split(",")
    .map((host) => host.trim())
    .filter(Boolean);

  return configured.length > 0 ? configured : DEFAULT_IMAGE_HOSTS;
}

// Content-Security-Policy is set per request (with a nonce) in middleware.ts.
const securityHeaders = [
  { key: "X-Frame-Options", value: "DENY" },
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  {
    key: "Permissions-Policy",
    value: "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
  },
];

/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  eslint: { ignoreDuringBuilds: true },
  typescript: { ignoreBuildErrors: true },
  images: {
    // Only https hosts explicitly configured here may be optimized by
    // next/image. Plain http is intentionally not allowed (mixed content and
    // SSRF against internal hosts).
    remotePatterns: getAllowedImageHosts().map((hostname) => ({
      protocol: "https",
      hostname,
    })),
  },
  async headers() {
    return [{ source: "/:path*", headers: securityHeaders }];
  },
};

module.exports = {
  nextConfig,
  DEFAULT_IMAGE_HOSTS,
  getAllowedImageHosts,
};
