export interface RegisterPayload {
  email: string;
  password: string;
  displayName?: string;
}

export async function registerUser(payload: RegisterPayload): Promise<{ ok: boolean }> {
  const res = await fetch('/api/auth/register', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });

  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    const message = Array.isArray(body.message) ? body.message[0] : (body.message ?? 'Registration failed');
    const err = new Error(message) as Error & { status?: number };
    err.status = res.status;
    throw err;
  }

  return res.json();
}
