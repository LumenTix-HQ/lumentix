import type { Event, PaginatedResponse } from "@/types/event";
import type { CreateEventFormValues } from "@/lib/schemas/create-event.schema";
import type { SponsorTier } from "@/components/SponsorTierCard";
import type {
  Achievement,
  ActivityResult,
  Challenge,
  ChallengeParticipation,
  GamificationProfile,
  LeaderboardEntry,
  LeaderboardPeriod,
  UserAchievement,
  ActivityType,
} from "@/types/gamification";
import type {
  CancellationReason,
  InsuranceClaimResult,
  InsurancePolicy,
  InsurancePool,
} from "@/types/insurance";
import type {
  GiftTicketInput,
  GiftWrapResult,
  UnwrapAnimation,
} from "@/types/gifting";

export interface SponsorEventSummary {
  id: string;
  title: string;
  sponsorTiers?: SponsorTier[];
}

import type {
  BuyResaleTicketDto,
  ListTicketForResaleDto,
  ResaleMarketplaceResponse,
  ResalePurchaseResult,
} from "@/types/resale";
import type {
  RecommendationResponse,
  UpdatePreferencesDto,
} from "@/types/recommendation";

export interface BatchTransferEntry {
  ticketId: string;
  recipientUserId: string;
}

export interface BatchTransferResult {
  success: boolean;
  transferredCount: number;
  errors?: string[];
}

import type {
  NotificationPreferences,
  SaveNotificationPreferences,
} from "@/types/notification-preference";


export interface EventTos {
  id: string;
  eventId: string;
  termsContent: string;
  liabilityDisclaimers?: string | null;
  customAgreements?: string | null;
  version: number;
  isActive: boolean;
  createdAt: string;
  updatedAt: string;
}

export type TicketBackgroundPattern =
  | "solid"
  | "dots"
  | "waves"
  | "gradient"
  | "custom_image";

export interface TicketLayoutElement {
  key: string;
  x: number;
  y: number;
  width?: number;
  height?: number;
}

export interface TicketDesign {
  id: string;
  eventId: string;
  name: string;
  backgroundPattern: TicketBackgroundPattern;
  backgroundImageUrl: string | null;
  backgroundColor: string;
  textColor: string;
  accentColor: string;
  logoUrl: string | null;
  layout: TicketLayoutElement[];
  isActive: boolean;
}

export interface SaveTicketDesignInput {
  name: string;
  backgroundPattern: TicketBackgroundPattern;
  backgroundImageUrl?: string | null;
  backgroundColor: string;
  textColor: string;
  accentColor: string;
  logoUrl?: string | null;
  layout: TicketLayoutElement[];
  isActive: boolean;
}

export interface RenderedTicketLayout {
  designId: string;
  eventId: string;
  name: string;
  background: {
    pattern: TicketBackgroundPattern;
    color: string;
    imageUrl: string | null;
    css: string;
  };
  colors: {
    text: string;
    accent: string;
  };
  logoUrl: string | null;
  layout: TicketLayoutElement[];
}

export interface SaveEventTosInput {
  termsContent: string;
  liabilityDisclaimers?: string;
  customAgreements?: string;
}

export interface TosTemplate {
  id: string;
  name: string;
  category: 'general' | 'liability' | 'media' | 'refund';
  description: string;
  defaultTerms: string;
  defaultDisclaimers: string;
  defaultAgreements: string;
}

export interface ScanVelocityResult {
  eventId: string;
  gateId: string | null;
  scansPerMinute: number;
}

export interface GateThroughputStats {
  gateId: string | null;
  scanVelocity: number;
  avgScanTimeMs: number;
  totalScans: number;
  failedScans: number;
  errorRate: number;
}

export interface ScanMetricData {
  id: string;
  eventId: string;
  gateId: string | null;
  scansPerMinute: number;
  avgScanTimeMs: number;
  totalScansInWindow: number;
  failedScans: number;
  errorRate: number;
  recordedAt: string;
}

export interface StaffingRecommendation {
  eventId: string;
  gateId: string | null;
  currentVelocity: number;
  recommendedGates: number;
  queueStatus: 'low' | 'optimal' | 'congested' | 'critical';
  recommendationText: string;
}

import type { AnalyticsDashboard } from "@/types/analytics";
import type {
  CreateEmailCampaignPayload,
  EmailCampaign,
  EmailCampaignAnalytics,
} from "@/types/email-campaign";
import type {
  CapacityMonitor,
  CapacitySnapshot,
  SensorSummary,
  SensorType,
  SpaceOptimisation,
} from "@/types/iot-capacity";

export interface RegisterSensorInput {
  name: string;
  type: SensorType;
  location?: string;
}

export interface UpdateCapacityLimitsInput {
  maxAttendees: number;
  reason?: string;
  pauseSalesAtLimit?: boolean;
}

const PROXY_BASE = "/api/proxy";

/** The events list endpoint may return a bare array or a paginated envelope. */
export type EventsResponse = Event[] | PaginatedResponse<Event>;
const DEFAULT_MAX_RETRIES = 3;
const DEFAULT_BASE_RETRY_DELAY_MS = 300;

class ApiProxyError extends Error {
  status: number;
  data?: any;
  constructor(status: number, message: string, data?: any) {
    super(message);
    this.name = "ApiProxyError";
    this.status = status;
    this.data = data;
  }
}

function isIdempotent(method?: string): boolean {
  const m = (method ?? "GET").toUpperCase();
  return m === "GET" || m === "HEAD";
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export interface RetryOptions {
  maxRetries?: number;
  baseDelayMs?: number;
}

/**
 * fetch wrapper that retries idempotent (GET/HEAD) requests with exponential
 * backoff on transient failures — network errors and 5xx responses — before
 * surfacing the result. Non-idempotent requests are never retried. The retry
 * budget is capped so a persistent failure surfaces promptly.
 */
export async function fetchWithRetry(
  url: string,
  init: RequestInit = {},
  { maxRetries = DEFAULT_MAX_RETRIES, baseDelayMs = DEFAULT_BASE_RETRY_DELAY_MS }: RetryOptions = {},
): Promise<Response> {
  const retryable = isIdempotent(init.method);
  let lastError: unknown;

  for (let attempt = 0; attempt <= maxRetries; attempt++) {
    try {
      const res = await fetch(url, init);
      if (retryable && res.status >= 500 && attempt < maxRetries) {
        await delay(baseDelayMs * 2 ** attempt);
        continue;
      }
      return res;
    } catch (err) {
      lastError = err;
      if (!retryable || attempt === maxRetries) throw err;
      await delay(baseDelayMs * 2 ** attempt);
    }
  }
  // Unreachable for retryable requests (loop returns or throws), but keeps TS happy.
  throw lastError instanceof Error ? lastError : new Error("Request failed");
}

type RefreshOutcome = "refreshed" | "still-valid" | "failed";

let pendingRefresh: Promise<RefreshOutcome> | null = null;

/** One refresh at a time per tab (and per browser where Web Locks exist). */
export function refreshSession(): Promise<RefreshOutcome> {
  if (!pendingRefresh) {
    const run = async (): Promise<RefreshOutcome> => {
      const res = await fetch("/api/auth/refresh", { method: "POST" });
      if (res.ok) return "refreshed";
      return res.status === 409 ? "still-valid" : "failed";
    };
    const locks = typeof navigator !== "undefined" ? (navigator as any).locks : undefined;
    const started: Promise<RefreshOutcome> = locks
      ? locks.request("lumentix-refresh", run)
      : run();
    pendingRefresh = started.finally(() => {
      pendingRefresh = null;
    });
  }
  return pendingRefresh;
}

async function request<T>(
  endpoint: string,
  options: RequestInit = {},
  isRetry = false,
  sessionIsValid = false,
): Promise<T> {
  const path = endpoint.startsWith("/") ? endpoint.slice(1) : endpoint;
  const url = `${PROXY_BASE}/${path}`;

  const res = await fetchWithRetry(url, {
    ...options,
    // Spread options first so the merged headers below are not replaced by the
    // caller's headers object (which would drop the default Content-Type).
    headers: {
      "Content-Type": "application/json",
      ...(options.headers ?? {}),
    },
  });

  if (res.status === 401) {
    if (!isRetry) {
      const outcome = await refreshSession();
      if (outcome !== "failed") {
        // "still-valid": another request may already have rotated the token.
        return request<T>(endpoint, options, true, outcome === "still-valid");
      }
    }
    if (sessionIsValid) {
      throw new ApiProxyError(401, "Request not authorised.");
    }

    // Only an already-authenticated user had a session to expire. Anonymous
    // visitors on public pages get a plain 401 so the caller can hide its
    // widget instead of being bounced to /login.
    if (authenticatedSession) {
      redirectToLogin();
      throw new ApiProxyError(401, "Session expired. Redirecting to login.");
    }
    throw new ApiProxyError(401, "Authentication required.");
  }

  if (!res.ok) {
    const body = await res.text();
    let message = `API error ${res.status}`;
    let data: any = undefined;
    try {
      const parsed = JSON.parse(body);
      data = parsed;
      message = Array.isArray(parsed.message) ? parsed.message[0] : (parsed.message ?? message);
    } catch {
      message = body || message;
    }
    throw new ApiProxyError(res.status, message, data);
  }
  if (res.status === 204) return null as T;
  return res.json();
}

/** Low-level proxied request, exposed so callers (and tests) can pass custom options. */
export const apiRequest = request;

/**
 * Whether the current browser session is backed by an authenticated user.
 * Sync is owned by AuthContext; the API client cannot read the HttpOnly cookie
 * itself. Anonymous visitors must never be redirected to /login just because a
 * public page called a guarded endpoint (#1616).
 */
let authenticatedSession = false;

export function setApiAuthState(isAuthenticated: boolean): void {
  authenticatedSession = isAuthenticated;
}

export function isApiAuthenticated(): boolean {
  return authenticatedSession;
}

function currentLocationPath(): string {
  if (typeof window === "undefined") return "/";
  const pathname = window.location.pathname || "/";
  const search = window.location.search || "";
  return `${pathname}${search}`;
}

function redirectToLogin(): void {
  if (typeof window === "undefined") return;
  window.location.href = `/login?redirect=${encodeURIComponent(currentLocationPath())}`;
}

export async function apiGet<T>(path: string): Promise<T> {
  return request<T>(path, { method: "GET" });
}

export async function apiPost<T>(path: string, body?: unknown): Promise<T> {
  return request<T>(path, {
    method: "POST",
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
}

export async function apiPatch<T>(path: string, body?: unknown): Promise<T> {
  return request<T>(path, {
    method: "PATCH",
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
}

export async function apiDelete<T>(path: string): Promise<T> {
  return request<T>(path, { method: "DELETE" });
}

export const apiClient = {
  login: (body: { email: string; password: string }) =>
    request<{ ok: boolean }>("/auth/login", {
      method: "POST",
      body: JSON.stringify(body),
    }),



  getEvents: (params?: Record<string, string>) => {
    const qs = params ? "?" + new URLSearchParams(params).toString() : "";
    return request<EventsResponse>(`/events${qs}`);
  },
  getEvent: (id: string) => request<Event>(`/events/${id}`),
  createEvent: (body: CreateEventFormValues) =>
    request<Event>("/events", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  patchEvent: (id: string, body: Partial<CreateEventFormValues>) =>
    request<Event>(`/events/${id}`, {
      method: "PATCH",
      body: JSON.stringify(body),
    }),

  getTransactions: (params?: Record<string, string>) => {
    const qs = params ? "?" + new URLSearchParams(params).toString() : "";
    return request<any>(`/transactions${qs}`);
  },
  getStellarTransactions: (params?: Record<string, string>) => {
    const qs = params ? "?" + new URLSearchParams(params).toString() : "";
    return request<any>(`/transactions/stellar${qs}`);
  },

  getMe: () =>
    request<{
      id: string;
      email: string;
      displayName: string | null;
      walletAddress: string | null;
      stellarPublicKey?: string | null;
      emailOptOut: boolean;
      createdAt: string;
    }>("/users/me"),

  getResaleMarketplace: (params?: Record<string, string>) => {
    const qs = params ? "?" + new URLSearchParams(params).toString() : "";
    return request<ResaleMarketplaceResponse>(`/resale/marketplace${qs}`);
  },
  listTicketForResale: (ticketId: string, dto: ListTicketForResaleDto) =>
    request(`/resale/list/${ticketId}`, {
      method: "POST",
      body: JSON.stringify(dto),
    }),
  buyResaleTicket: (ticketId: string, dto: BuyResaleTicketDto) =>
    request<ResalePurchaseResult>(`/resale/buy/${ticketId}`, {
      method: "POST",
      body: JSON.stringify(dto),
    }),
  cancelResaleListing: (ticketId: string) =>
    request(`/resale/cancel/${ticketId}`, { method: "POST" }),

  batchTransferTickets: (transfers: BatchTransferEntry[]) =>
    request<BatchTransferResult>("/tickets/batch-transfer", {
      method: "POST",
      body: JSON.stringify({ transfers }),
    }),

  giftTicket: (ticketId: string, body: GiftTicketInput) =>
    request<GiftWrapResult>(`/tickets/${ticketId}/gift`, {
      method: "POST",
      body: JSON.stringify(body),
    }),

  rescheduleGift: (giftId: string, scheduledFor: string) =>
    request<GiftWrapResult>(`/tickets/gifts/${giftId}/schedule`, {
      method: "POST",
      body: JSON.stringify({ scheduledFor }),
    }),

  unwrapGift: (giftId: string) =>
    request<UnwrapAnimation>(`/tickets/gifts/${giftId}/unwrap`, {
      method: "POST",
    }),

  cancelGift: (giftId: string) =>
    request<GiftWrapResult>(`/tickets/gifts/${giftId}/cancel`, {
      method: "POST",
    }),

  patchMe: (body: { displayName?: string }) =>
    request<{ id: string; displayName: string | null }>("/users/me", {
      method: "PATCH",
      body: JSON.stringify(body),
    }),

  patchPreferences: (body: { emailOptOut?: boolean }) =>
    request<{ emailOptOut: boolean }>("/users/me/notification-preferences", {
      method: "PATCH",
      body: JSON.stringify(body),
    }),

  deactivateAccount: () =>
    request<void>("/users/me", {
      method: "DELETE",
    }),

  getNotificationPreferences: () =>
    request<NotificationPreferences>("/notifications/preferences"),

  saveNotificationPreferences: (body: SaveNotificationPreferences) =>
    request<NotificationPreferences>("/notifications/preferences", {
      method: "PUT",
      body: JSON.stringify(body),
    }),

  logout: async () => {
    // Hit the Next.js route directly — routing it through `request()` would
    // prepend PROXY_BASE and resolve to the wrong backend path.
    await fetch("/api/auth/logout", { method: "POST", credentials: "include" });
    return { ok: true };
  },

  // Gamification — auth is attached by /api/proxy from the session cookie
  getMyGamificationProfile: () => request<GamificationProfile>("/gamification/profile/me"),
  getAllAchievements: () => request<Achievement[]>("/gamification/achievements"),
  getMyAchievements: () => request<UserAchievement[]>("/gamification/achievements/mine"),
  getLeaderboard: (period: LeaderboardPeriod, limit = 50) =>
    request<LeaderboardEntry[]>(
      `/gamification/leaderboard?${new URLSearchParams({ period, limit: String(limit) }).toString()}`,
    ),
  getActiveChallenges: () => request<Challenge[]>("/gamification/challenges"),
  getMyChallenges: () => request<ChallengeParticipation[]>("/gamification/challenges/mine"),
  joinChallenge: (challengeId: string) =>
    request<ChallengeParticipation>(`/gamification/challenges/${challengeId}/join`, {
      method: "POST",
    }),
  recordActivity: (body: { activityType: ActivityType; metadata?: Record<string, unknown> }) =>
    request<ActivityResult>("/gamification/activity", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  // Ticket insurance
  getMyInsurancePolicies: () => request<InsurancePolicy[]>("/insurance/me"),
  getInsurancePool: () => request<InsurancePool>("/insurance/pool"),
  purchaseInsurance: (body: { ticketId: string }) =>
    request<InsurancePolicy>("/insurance/purchase", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  fileInsuranceClaim: (body: { ticketId: string; cancellationReason: CancellationReason }) =>
    request<InsuranceClaimResult>("/insurance/claim", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  getSponsorEvent: (id: string) => request<SponsorEventSummary>(`/events/${id}`),
  submitReview: (body: { eventId: string; ticketId: string; rating: number; comment?: string }) =>
    request<any>("/reviews", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  getMyReviews: () =>
    request<any>("/reviews/me"),

  getOrganizerReputation: (organizerId: string) =>
    request<any>(`/reviews/reputation/${organizerId}`),

  getEventSentiment: (eventId: string) =>
    request<any>(`/reviews/events/${eventId}/sentiment`),

  // Recommendations (#1619): the backend exposes the caller's own data at
  // /recommendations/me; /recommendations/:userId is ADMIN-only.
  getRecommendations: (limit?: number) =>
    request<RecommendationResponse>(`/recommendations/me${limit ? `?limit=${limit}` : ""}`),

  updateUserPreferences: (body: UpdatePreferencesDto) =>
    request<any>("/recommendations/me/preferences", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),

  // Terms of Service (Issue #1191) — auth is attached by /api/proxy
  saveEventTos: (eventId: string, body: SaveEventTosInput) =>
    request<EventTos>(`/events/${eventId}/terms-of-service`, {
      method: "PATCH",
      body: JSON.stringify(body),
    }),

  validateTosAgreement: (eventId: string, version: number) =>
    request<boolean>(`/events/${eventId}/terms-of-service/validate/${version}`, {
      method: "POST",
    }),

  fetchTosForCheckout: (eventId: string) =>
    request<EventTos>(`/events/${eventId}/terms-of-service`),

  getTosTemplates: (eventId: string = "default") =>
    request<TosTemplate[]>(`/events/${eventId}/terms-of-service/templates`),

  applyTosTemplate: (
    eventId: string,
    templateId: string,
    customOverrides?: Partial<SaveEventTosInput>,
  ) =>
    request<EventTos>(`/events/${eventId}/terms-of-service/apply-template/${templateId}`, {
      method: "POST",
      body: JSON.stringify(customOverrides ?? {}),
    }),

  listTicketDesigns: (eventId: string) =>
    request<TicketDesign[]>(`/events/${eventId}/ticket-designs`),
  saveTicketDesign: (eventId: string, body: SaveTicketDesignInput) =>
    request<TicketDesign>(`/events/${eventId}/ticket-designs`, {
      method: "POST",
      body: JSON.stringify(body),
    }),
  updateTicketDesign: (
    eventId: string,
    designId: string,
    body: SaveTicketDesignInput,
  ) =>
    request<TicketDesign>(`/events/${eventId}/ticket-designs/${designId}`, {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  renderTicketLayout: (eventId: string, designId: string) =>
    request<RenderedTicketLayout>(
      `/events/${eventId}/ticket-designs/${designId}/render`,
    ),
  compileDesignThemes: (eventId: string) =>
    request<RenderedTicketLayout[]>(`/events/${eventId}/ticket-designs/themes`),

  // Scan Velocity & Gate Throughput (Issue #1195)
  calculateScanVelocity: (eventId: string, gateId?: string) =>
    request<ScanVelocityResult>(
      `/events/${eventId}/scan-analytics/scan-velocity${gateId ? `?gateId=${encodeURIComponent(gateId)}` : ""}`,
    ),

  trackGateThroughput: (eventId: string, gateId?: string) =>
    request<GateThroughputStats>(
      `/events/${eventId}/scan-analytics/throughput${gateId ? `?gateId=${encodeURIComponent(gateId)}` : ""}`,
    ),

  fetchRealtimeScanSpeed: (eventId: string, gateId?: string, minutesBack: number = 5) => {
    const params = new URLSearchParams();
    if (gateId) params.set("gateId", gateId);
    if (minutesBack) params.set("minutesBack", minutesBack.toString());
    const qs = params.toString() ? `?${params.toString()}` : "";
    return request<ScanMetricData[]>(`/events/${eventId}/scan-analytics/realtime-speed${qs}`);
  },

  getStaffingRecommendation: (eventId: string, gateId?: string) =>
    request<StaffingRecommendation>(
      `/events/${eventId}/scan-analytics/staffing-recommendation${gateId ? `?gateId=${encodeURIComponent(gateId)}` : ""}`,
    ),

  getEventAnalyticsDashboard: (eventId: string, _token?: string | null) =>
    request<AnalyticsDashboard>(`/analytics/events/${eventId}/dashboard`),

  // Email campaigns
  listEmailCampaigns: (_token?: string) =>
    request<EmailCampaign[]>("/campaigns"),
  createEmailCampaign: (body: CreateEmailCampaignPayload, _token?: string) =>
    request<EmailCampaign>("/campaigns", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  getEmailCampaignAnalytics: (campaignId: string, _token?: string) =>
    request<EmailCampaignAnalytics>(`/campaigns/${campaignId}/analytics`),
  sendMarketingEmails: (campaignId: string, _token?: string) =>
    request<EmailCampaign>(`/campaigns/${campaignId}/send`, { method: "POST" }),
  cancelEmailCampaign: (campaignId: string, _token?: string) =>
    request<EmailCampaign>(`/campaigns/${campaignId}/cancel`, { method: "POST" }),

  // Venue capacity (IoT)
  registerSensor: (eventId: string, body: RegisterSensorInput, _token?: string) =>
    request<SensorSummary & { apiKeyPlaintext: string }>(
      `/events/${eventId}/capacity/sensors`,
      { method: "POST", body: JSON.stringify(body) },
    ),
  updateCapacityLimits: (
    eventId: string,
    body: UpdateCapacityLimitsInput,
    _token?: string,
  ) =>
    request<void>(`/events/${eventId}/capacity/limits`, {
      method: "PUT",
      body: JSON.stringify(body),
    }),
  monitorVenueCapacity: (eventId: string, _token?: string) =>
    request<CapacityMonitor>(`/events/${eventId}/capacity/monitor`),
  optimizeSpaceUsage: (eventId: string, _token?: string) =>
    request<SpaceOptimisation>(`/events/${eventId}/capacity/optimize`),
  getCapacityHistory: (eventId: string, _token?: string, limit = 50) =>
    request<CapacitySnapshot[]>(`/events/${eventId}/capacity/history?limit=${limit}`),
};
