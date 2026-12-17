'use client';

import { useState, useEffect } from 'react';
import { useRouter, useSearchParams } from 'next/navigation';
import { useTranslations } from 'next-intl';
import Link from 'next/link';
import { useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { safeRedirect } from '@/lib/auth/safe-redirect';
import { useAuth } from '@/contexts/AuthContext';
import { loginSchema, type LoginFormValues } from '@/lib/schemas/auth.schema';

export default function LoginPage() {
  const t = useTranslations('Auth');
  const router = useRouter();
  const { refreshUser } = useAuth();
  const searchParams = useSearchParams();
  // Only allow same-site relative redirects (no open redirect to //host or http://host).
  const requestedRedirect = searchParams.get('redirect');

  const [serverError, setServerError] = useState('');
  // Lets end-to-end tests wait until React has attached the submit handler.
  const [hydrated, setHydrated] = useState(false);
  useEffect(() => setHydrated(true), []);

  const {
    register,
    handleSubmit,
    formState: { errors, isSubmitting },
  } = useForm<LoginFormValues>({ resolver: zodResolver(loginSchema) });

  const onSubmit = handleSubmit(async ({ email, password }) => {
    setServerError('');
    try {
      // The Next.js route forwards the credentials to the API and sets the HttpOnly
      // lumentix_* session cookies, so no token ever reaches client-side JS.
      const res = await fetch('/api/auth/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email, password }),
      });

      if (!res.ok) {
        if (res.status === 401) throw new Error('Invalid email or password credentials');
        throw new Error('Login failed. Please try again.');
      }

      await refreshUser();
      router.push(safeRedirect(requestedRedirect, window.location.origin));
    } catch (err) {
      setServerError(err instanceof Error ? err.message : 'Login failed');
    }
  });

  const inputClass = (hasError: boolean) =>
    `w-full bg-gray-900 border rounded-lg p-2.5 text-sm text-white focus:outline-none focus:border-blue-500 ${
      hasError ? 'border-red-500/60' : 'border-gray-700'
    }`;

  return (
    <main className="min-h-screen bg-gray-900 flex items-center justify-center p-4 text-white">
      <div className="bg-gray-800 border border-gray-700 p-8 rounded-2xl max-w-md w-full shadow-2xl space-y-6">
        <div className="text-center space-y-1">
          <h1 className="text-2xl font-bold">{t('loginTitle')}</h1>
          <p className="text-xs text-gray-400">{t('loginSubtitle')}</p>
        </div>

        {serverError && (
          <div className="p-3 bg-red-500/15 border border-red-500/30 rounded-lg text-xs text-red-300">
            {serverError}
          </div>
        )}

        <form method="post" action="/api/auth/login" data-hydrated={hydrated} onSubmit={onSubmit} className="space-y-4" noValidate>
          <div>
            <label htmlFor="email" className="block text-xs font-semibold text-gray-300 mb-1">{t('emailAddress')}</label>
            <input
              id="email"
              type="email"
              className={inputClass(!!errors.email)}
              placeholder="user@example.com"
              {...register('email')}
            />
            {errors.email && <p className="text-red-400 text-xs mt-1">{errors.email.message}</p>}
          </div>

          <div>
            <label htmlFor="password" className="block text-xs font-semibold text-gray-300 mb-1">{t('password')}</label>
            <input
              id="password"
              type="password"
              className={inputClass(!!errors.password)}
              placeholder="••••••••"
              {...register('password')}
            />
            {errors.password && <p className="text-red-400 text-xs mt-1">{errors.password.message}</p>}
          </div>

          <button
            type="submit"
            disabled={isSubmitting}
            className="w-full py-2.5 bg-blue-600 hover:bg-blue-500 disabled:opacity-50 text-white font-semibold text-xs rounded-lg transition"
          >
            {isSubmitting ? t('signingIn') : t('signIn')}
          </button>
        </form>

        <div className="flex justify-between text-xs text-gray-400 pt-2 border-t border-gray-700">
          <Link href="/register" className="hover:text-blue-400">{t('createAccount')}</Link>
          <Link href="/forgot-password" className="hover:text-blue-400">{t('forgotPassword')}</Link>
        </div>
      </div>
    </main>
  );
}
