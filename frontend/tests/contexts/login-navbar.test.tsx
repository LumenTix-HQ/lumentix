import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { AuthProvider, useAuth } from '@/contexts/AuthContext';

vi.mock('next/navigation', () => ({ useRouter: () => ({ replace: vi.fn(), refresh: vi.fn() }) }));

function Probe() {
  const { user, refreshUser } = useAuth();
  return (
    <>
      <button onClick={() => void refreshUser()}>signed in</button>
      <span>{user?.email ?? 'anonymous'}</span>
    </>
  );
}

describe('post-login user refresh (#1774)', () => {
  it('shows the email without a reload', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: false })
      .mockResolvedValue({
        ok: true,
        json: async () => ({ id: '1', email: 'a@b.co', role: 'ADMIN' }),
      });
    vi.stubGlobal('fetch', fetchMock);
    render(
      <AuthProvider>
        <Probe />
      </AuthProvider>,
    );
    expect(await screen.findByText('anonymous')).toBeInTheDocument();
    fireEvent.click(screen.getByText('signed in'));
    expect(await screen.findByText('a@b.co')).toBeInTheDocument();
  });
});
