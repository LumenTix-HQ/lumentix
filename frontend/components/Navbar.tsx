'use client';

import { useState, useEffect, useRef, useCallback } from "react";
import { useDismiss } from "@/hooks/useDismiss";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useTranslations } from "next-intl";
import { useWallet } from "@/contexts/WalletContext";
import { useAuth } from "@/contexts/AuthContext";
import { hasRole, ROLES } from "@/lib/auth/roles";
import { NetworkSwitcher } from "@/components/NetworkSwitcher";
import { WalletButton } from "@/components/WalletButton";
import MobileDrawer from "@/components/MobileDrawer";
import LocaleSwitcher from "@/components/LocaleSwitcher";
import ThemeToggle from "@/components/ThemeToggle";

interface NavLink {
  name: string;
  href: string;
  requiresAuth?: boolean;
}

const navLinkDefs: Array<{ key: "events" | "create" | "myTickets"; href: string; requiresAuth?: boolean }> = [
  { key: "events", href: "/events" },
  { key: "create", href: "/create", requiresAuth: true },
  { key: "myTickets", href: "/my-tickets", requiresAuth: true },
];

const Navbar = () => {
  const t = useTranslations("Nav");
  const pathname = usePathname();
  const router = useRouter();
  const { isConnected } = useWallet();
  const { user, isAuthenticated, logout } = useAuth();
  const [isScrolled, setIsScrolled] = useState(false);
  const [isDrawerOpen, setIsDrawerOpen] = useState(false);
  const [showProfileDropdown, setShowProfileDropdown] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleScroll = () => {
      setIsScrolled(window.scrollY > 10);
    };
    window.addEventListener("scroll", handleScroll, { passive: true });
    return () => window.removeEventListener("scroll", handleScroll);
  }, []);

  const closeProfileDropdown = useCallback(() => setShowProfileDropdown(false), []);
  useDismiss(dropdownRef, showProfileDropdown, closeProfileDropdown);

  const isActive = (href: string) => {
    if (href === "/") return pathname === href;
    return pathname.startsWith(href);
  };

  const visibleLinks: NavLink[] = navLinkDefs
    .filter((link) => !link.requiresAuth || isAuthenticated)
    .filter((link) => link.key !== "create" || hasRole(user?.role, ROLES.ORGANIZER, ROLES.ADMIN))
    .map((link) => ({ name: t(link.key), href: link.href, requiresAuth: link.requiresAuth }));

  const handleLogout = async () => {
    setShowProfileDropdown(false);
    await logout();
    router.push("/");
  };

  return (
    <>
      <nav
        className={`fixed top-0 left-0 right-0 z-50 h-16 transition-all duration-300 ${
          isScrolled
            ? "bg-[#060609]/80 backdrop-blur-xl shadow-lg shadow-black/10"
            : "bg-[#060609]/40"
        }`}
      >
        <div className="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 h-full">
          <div className="flex items-center justify-between h-full">
            <Link href="/" className="flex items-center gap-2 shrink-0">
              <span className="text-xl font-bold text-white tracking-tight">
                Lumentix
              </span>
            </Link>

            <div className="hidden md:flex items-center gap-8">
              {visibleLinks.map((link) => (
                <Link
                  key={link.href}
                  href={link.href}
                  className={`text-sm font-medium transition-colors hover:text-white ${
                    isActive(link.href)
                      ? "text-white"
                      : "text-gray-400"
                  }`}
                >
                  {link.name}
                </Link>
              ))}
            </div>

            <div className="hidden md:flex items-center gap-4">
              <ThemeToggle />
              <LocaleSwitcher />
              <NetworkSwitcher />
              <WalletButton />
              {isAuthenticated ? (
                <div className="relative" ref={dropdownRef}>
                  <button
                    onClick={() => setShowProfileDropdown(!showProfileDropdown)}
                    aria-haspopup="true"
                    aria-expanded={showProfileDropdown}
                    aria-controls="profile-menu"
                    className="flex items-center gap-2 px-3 py-1.5 rounded-lg text-sm font-medium text-gray-300 hover:text-white hover:bg-white/10 transition-colors"
                  >
                    <div className="w-7 h-7 rounded-full bg-gradient-to-br from-purple-500 to-blue-500 flex items-center justify-center text-white text-xs font-bold">
                      {user?.email?.charAt(0).toUpperCase() ?? "U"}
                    </div>
                    <span className="hidden lg:inline max-w-[120px] truncate">{user?.email}</span>
                    <svg className={`w-4 h-4 transition-transform ${showProfileDropdown ? "rotate-180" : ""}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 9l-7 7-7-7" />
                    </svg>
                  </button>
                  {showProfileDropdown && (
                    <div id="profile-menu" className="absolute right-0 top-full mt-2 w-48 bg-[#0a0a0f] border border-white/10 rounded-xl shadow-xl overflow-hidden">
                      <div className="px-4 py-3 border-b border-white/10">
                        <p className="text-sm text-white font-medium truncate">{user?.email}</p>
                        <p className="text-xs text-gray-500 capitalize">{user?.role}</p>
                      </div>
                      <Link
                        href="/profile"
                        onClick={() => setShowProfileDropdown(false)}
                        className="block px-4 py-2.5 text-sm text-gray-300 hover:text-white hover:bg-white/5 transition-colors"
                      >
                        {t("profile")}
                      </Link>
                      <Link
                        href="/my-tickets"
                        onClick={() => setShowProfileDropdown(false)}
                        className="block px-4 py-2.5 text-sm text-gray-300 hover:text-white hover:bg-white/5 transition-colors"
                      >
                        {t("myTickets")}
                      </Link>
                      {user?.role?.toUpperCase() === 'ADMIN' && (
                        <>
                          <Link
                            href="/admin/users"
                            onClick={() => setShowProfileDropdown(false)}
                            className="block px-4 py-2.5 text-sm text-purple-300 hover:text-purple-200 hover:bg-white/5 transition-colors"
                          >
                            Admin Panel
                          </Link>
                          <Link
                            href="/admin/audit-logs"
                            onClick={() => setShowProfileDropdown(false)}
                            className="block px-4 py-2.5 text-sm text-purple-300 hover:text-purple-200 hover:bg-white/5 transition-colors"
                          >
                            Audit Logs
                          </Link>
                        </>
                      )}
                      <button
                        onClick={handleLogout}
                        className="w-full text-left px-4 py-2.5 text-sm text-red-400 hover:text-red-300 hover:bg-white/5 transition-colors"
                      >
                        {t("logout")}
                      </button>
                    </div>
                  )}
                </div>
              ) : (
                <div className="flex items-center gap-2">
                  <Link
                    href="/login"
                    className="px-3 py-1.5 text-sm font-medium text-gray-300 hover:text-white transition-colors"
                  >
                    {t("login")}
                  </Link>
                  <Link
                    href="/register"
                    className="px-4 py-1.5 text-sm font-medium text-white bg-white/10 hover:bg-white/20 rounded-lg transition-colors"
                  >
                    {t("register")}
                  </Link>
                </div>
              )}
            </div>

            <div className="flex items-center gap-1 md:hidden">
              <ThemeToggle />
              <button
                onClick={() => setIsDrawerOpen(true)}
                className="p-2 text-gray-400 hover:text-white transition-colors"
                aria-label="Open menu"
                aria-haspopup="dialog"
                aria-expanded={isDrawerOpen}
                aria-controls="mobile-menu"
              >
                <svg className="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 6h16M4 12h16M4 18h16" />
                </svg>
              </button>
            </div>
          </div>
        </div>
      </nav>

      <MobileDrawer
        isOpen={isDrawerOpen}
        onClose={() => setIsDrawerOpen(false)}
        navLinks={visibleLinks}
        isAuthenticated={isAuthenticated}
        user={user}
        onLogout={handleLogout}
      />
    </>
  );
}

export default Navbar;
