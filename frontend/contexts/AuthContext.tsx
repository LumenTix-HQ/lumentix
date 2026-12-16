'use client';

import React, { createContext, useContext, useState, useEffect, useCallback } from 'react';
import { setOfflineUser } from '@/lib/pwa/offline-events';
import { useRouter } from 'next/navigation';
import { clearTokens } from '@/lib/auth/auth';
import { normalizeRole, ROLES, type Role } from '@/lib/auth/roles';
import { setApiAuthState, refreshSession } from '@/lib/api-client';

interface User {
  id: string;
  email: string;
  role: Role;
}

interface AuthContextType {
  user: User | null;
  isAuthenticated: boolean;
  isLoading: boolean;
  logout: () => Promise<void>;
  /** Re-reads the signed-in user, e.g. right after logging in. */
  refreshUser: () => Promise<void>;
}

const AuthContext = createContext<AuthContextType>({
  user: null,
  isAuthenticated: false,
  isLoading: true,
  logout: async () => {},
  refreshUser: async () => {},
});

export const AuthProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const router = useRouter();
  const [user, setUser] = useState<User | null>(null);
  const [isLoading, setIsLoading] = useState(true);

  // Auth lives in an httpOnly cookie the client can't read, so the current user
  // is resolved by asking the backend through /api/proxy.
  const refreshUser = useCallback(async () => {
    setIsLoading(true);
    try {
      let res = await fetch('/api/proxy/auth/me', { credentials: 'include' });
      if (res.status === 401 && (await refreshSession()) !== 'failed') {
        res = await fetch('/api/proxy/auth/me', { credentials: 'include' });
      }
      if (!res.ok) {
        setUser(null);
        return;
      }
      const data = await res.json();
      setUser({
        id: data.id,
        email: data.email,
        role: normalizeRole(data.role) ?? ROLES.ATTENDEE,
      });
    } catch {
      setUser(null);
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshUser();
  }, [refreshUser]);

  // Keep the API client's notion of "signed in" in sync with the resolved user
  // (see #1616: only authenticated sessions may be redirected on a 401).
  useEffect(() => {
    setApiAuthState(!!user);
    if (user) setOfflineUser(user.id);
  }, [user]);

  const logout = async () => {
    // Await revocation + cookie clearing before navigating: a client-side
    // navigation can abort the in-flight POST, leaving the session (and the
    // refresh token) alive.
    await clearTokens();
    setUser(null);
    router.replace('/');
    router.refresh();
  };

  return (
    <AuthContext.Provider value={{ user, isAuthenticated: !!user, isLoading, logout, refreshUser }}>
      {children}
    </AuthContext.Provider>
  );
};

export const useAuth = () => useContext(AuthContext);
