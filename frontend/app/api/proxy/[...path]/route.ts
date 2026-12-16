import { NextRequest, NextResponse } from 'next/server';
import { forwardedHeaders } from '@/lib/server/forwarded-headers';

const BACKEND_URL = process.env.NEXT_PUBLIC_API_URL ?? 'http://localhost:3000';
const BACKEND_ORIGIN = new URL(BACKEND_URL).origin;

/** Top-level backend prefixes the browser is never allowed to reach via the proxy. */
const BLOCKED_PREFIXES = ['internal'];

/** Endpoints whose responses carry session tokens; only /api/auth/* may call them. */
const TOKEN_ENDPOINTS = [
  'auth/register',
  'auth/login',
  'auth/refresh',
  'auth/wallet-verify',
  'auth/google/callback',
];

function badRequest(message: string): NextResponse {
  return NextResponse.json({ message }, { status: 400 });
}

/**
 * A catch-all segment is only safe when it is a plain path fragment. Rejecting
 * ':' and leading '/' prevents a crafted path (e.g. `https://attacker/...`)
 * from escaping the configured backend origin — the proxy attaches the caller's
 * bearer token, so forwarding it elsewhere would leak the session.
 */
function isSafeSegment(segment: string): boolean {
  return (
    segment.length > 0 &&
    !segment.includes(':') &&
    !segment.includes('\\') &&
    segment !== '.' &&
    segment !== '..' &&
    !segment.startsWith('/')
  );
}

/**
 * Resolve the upstream URL for the given path segments, or `null` when the
 * request must be rejected. Every segment is percent-encoded and the join is
 * anchored to the backend origin, then re-checked after resolution.
 */
function resolveUpstreamUrl(
  segments: string[],
  search: string,
): URL | null {
  if (segments.length === 0 || !segments.every(isSafeSegment)) {
    return null;
  }

  if (BLOCKED_PREFIXES.includes(segments[0])) {
    return null;
  }

  const encodedPath = '/' + segments.map(encodeURIComponent).join('/');

  let url: URL;
  try {
    url = new URL(encodedPath, BACKEND_URL);
  } catch {
    return null;
  }

  // Re-check both block lists against what will actually be requested.
  const parts = url.pathname.split('/').filter(Boolean);
  if (
    url.origin !== BACKEND_ORIGIN ||
    BLOCKED_PREFIXES.includes(parts[0]) ||
    TOKEN_ENDPOINTS.includes(parts.join('/').toLowerCase())
  ) {
    return null;
  }

  url.search = search;
  return url;
}

/** Copy the upstream body and the response headers we care about preserving. */
async function forwardResponse(upstream: Response): Promise<NextResponse> {
  // Read raw bytes so binary responses (QR images) are not corrupted and text
  // responses (iCal/CSV) keep their encoding.
  const buffer = await upstream.arrayBuffer();
  const res = new NextResponse(buffer, { status: upstream.status });

  const contentType = upstream.headers.get('content-type');
  if (contentType) {
    res.headers.set('Content-Type', contentType);
  }
  const contentDisposition = upstream.headers.get('content-disposition');
  if (contentDisposition) {
    res.headers.set('Content-Disposition', contentDisposition);
  }
  return res;
}

async function proxyRequest(
  request: NextRequest,
  segments: string[],
  accessToken?: string,
): Promise<NextResponse> {
  const url = resolveUpstreamUrl(segments, request.nextUrl.search);
  if (!url) {
    return badRequest('Invalid proxy path');
  }

  const contentType = request.headers.get('content-type') ?? 'application/json';
  // Multipart bodies carry binary data and a boundary token; decoding them as
  // text corrupts the payload, so they are forwarded as raw bytes instead.
  const isBinaryBody = !contentType.includes('application/json');

  const headers = forwardedHeaders(request);
  headers.set('Content-Type', contentType);
  if (accessToken) {
    headers.set('Authorization', `Bearer ${accessToken}`);
  }

  const init: RequestInit = {
    method: request.method,
    headers,
  };

  if (request.method !== 'GET' && request.method !== 'HEAD') {
    init.body = isBinaryBody ? await request.arrayBuffer() : await request.text();
  }

  const backendResponse = await fetch(url.toString(), init);

  // No refresh and no cookie changes here: the browser refreshes once, through
  // /api/auth/refresh, so rotated tokens are never replayed.
  return forwardResponse(backendResponse);
}

async function handle(
  request: NextRequest,
  params: Promise<{ path: string[] }>,
): Promise<NextResponse> {
  const { path } = await params;
  const accessToken = request.cookies.get('lumentix_access_token')?.value;
  return proxyRequest(request, path ?? [], accessToken);
}

export async function GET(
  request: NextRequest,
  { params }: { params: Promise<{ path: string[] }> },
) {
  return handle(request, params);
}

export async function POST(
  request: NextRequest,
  { params }: { params: Promise<{ path: string[] }> },
) {
  return handle(request, params);
}

export async function PUT(
  request: NextRequest,
  { params }: { params: Promise<{ path: string[] }> },
) {
  return handle(request, params);
}

export async function PATCH(
  request: NextRequest,
  { params }: { params: Promise<{ path: string[] }> },
) {
  return handle(request, params);
}

export async function DELETE(
  request: NextRequest,
  { params }: { params: Promise<{ path: string[] }> },
) {
  return handle(request, params);
}
