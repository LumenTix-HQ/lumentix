import * as Joi from 'joi';
import { Keypair, StrKey } from '@stellar/stellar-sdk';

export const envValidationSchema = Joi.object({
  // App
  PORT: Joi.number().default(3000),
  NODE_ENV: Joi.string().valid('development', 'production', 'test').default('development'),

  // Database
  DB_HOST: Joi.string().required(),
  DB_PORT: Joi.number().default(5432),
  DB_USERNAME: Joi.string().required(),
  DB_PASSWORD: Joi.string().required(),
  DB_NAME: Joi.string().required(),

  // JWT
  JWT_SECRET: Joi.string().min(32).required(),
  JWT_EXPIRES_IN: Joi.string().default('1h'),

  // MFA: organizers must sign in with a second factor to use organizer-only
  // event routes. Unset = on, except NODE_ENV=test (see OrganizerMfaGuard).
  MFA_REQUIRED_FOR_ORGANIZERS: Joi.boolean().optional(),

  // Stellar
  STELLAR_NETWORK: Joi.string().valid('testnet', 'mainnet').required(),
  HORIZON_URL: Joi.string().uri().required(),
  NETWORK_PASSPHRASE: Joi.string().required(),
  PLATFORM_PUBLIC_KEY: Joi.string()
    .required()
    .custom((value: string, helpers) =>
      StrKey.isValidEd25519PublicKey(value) ? value : helpers.error('any.invalid'),
    ),
  PLATFORM_SECRET_KEY: Joi.string()
    .required()
    .custom((value: string, helpers) => {
      const publicKey = helpers.state.ancestors[0].PLATFORM_PUBLIC_KEY;
      return StrKey.isValidEd25519SecretSeed(value) &&
        Keypair.fromSecret(value).publicKey() === publicKey
        ? value
        : helpers.error('any.invalid');
    }),
  PLATFORM_PUBLIC_KEY: Joi.string().required(),
  PLATFORM_SECRET_KEY: Joi.string().required(),
  // "CODE:ISSUER,CODE:ISSUER" for every non-XLM currency that is accepted.
  STELLAR_ASSET_ISSUERS: Joi.string().allow('').optional(),

  // Redis
  // REDIS_URL takes precedence over the discrete variables when set.
  REDIS_URL: Joi.string().uri({ scheme: ['redis', 'rediss'] }).optional(),
  REDIS_HOST: Joi.string().default('localhost'),
  REDIS_PORT: Joi.number().default(6379),
  REDIS_USERNAME: Joi.string().allow('').optional(),
  REDIS_PASSWORD: Joi.string().allow('').optional(),
  REDIS_DB: Joi.number().integer().min(0).default(0),
  REDIS_TLS: Joi.boolean().default(false),

  // Public API protection
  RATE_LIMIT_WINDOW_SECONDS: Joi.number().integer().positive().default(60),
  RATE_LIMIT_PER_IP: Joi.number().integer().positive().default(100),
  RATE_LIMIT_PER_API_KEY: Joi.number().integer().positive().default(1000),
  RATE_LIMIT_BLOCK_SECONDS: Joi.number().integer().positive().default(900),

  // Age proof signing (falls back to JWT_SECRET when unset)
  ZKP_SIGNING_SECRET: Joi.string().min(32).optional(),

  // Ticket Signing
  TICKET_SIGNING_SECRET: Joi.string().required(),
  TICKET_SIGNING_PUBLIC_KEY: Joi.string().required(),

  // SMTP
  SMTP_HOST: Joi.string().required(),
  SMTP_PORT: Joi.number().required(),
  SMTP_USER: Joi.string().required(),
  SMTP_PASS: Joi.string().required(),
  MAIL_FROM: Joi.string().email().required(),

  // CORS
  CORS_ORIGIN: Joi.string().default('http://localhost:3000'),

  // Refund policy
  // The full-refund window must end before the cutoff, otherwise the partial
  // tier never applies.
  FULL_REFUND_WINDOW_HOURS: Joi.number().default(24),
  REFUND_CUTOFF_HOURS: Joi.number()
    .greater(Joi.ref('FULL_REFUND_WINDOW_HOURS'))
    .default(72),
  // Refunds close this many hours before the event starts. Separate from
  // REFUND_CUTOFF_HOURS, which counts hours since purchase.
  EVENT_REFUND_CUTOFF_HOURS: Joi.number().min(0).default(24),

  // Loyalty: balances expire after this many days without activity
  LOYALTY_POINTS_INACTIVITY_DAYS: Joi.number().integer().min(1).default(365),

  // Insurance: claims with coverage above this always go to a human reviewer
  INSURANCE_AUTO_APPROVE_MAX_COVERAGE: Joi.number().min(0).default(500),
  PARTIAL_REFUND_RATE: Joi.number().default(0.5),

  // Audit retention
  AUDIT_RETENTION_DAYS: Joi.number().default(90),

  // Multi-signature payout
  MULTISIG_REQUIRED_SIGNATURES: Joi.number().default(2).min(1).max(10),

  // Webhook delivery
  WEBHOOK_SECRET: Joi.string().required(),

  // Internal service-to-service
  INTERNAL_SECRET: Joi.string().required(),

  // Google OAuth
  GOOGLE_CLIENT_ID: Joi.string().required(),
  GOOGLE_CLIENT_SECRET: Joi.string().required(),
  GOOGLE_CALLBACK_URL: Joi.string().uri().required(),

  // Escrow encryption
  ESCROW_ENCRYPTION_SECRET: Joi.string().required(),
});
