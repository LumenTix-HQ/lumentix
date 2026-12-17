import { ClassSerializerInterceptor, Module } from '@nestjs/common';
import { ScheduleModule } from '@nestjs/schedule';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { envValidationSchema } from './config/env.validation';
import { stellarConfig } from './stellar/stellar.config';
import { BullModule } from '@nestjs/bull';
import { ThrottlerModule, ThrottlerGuard, seconds } from '@nestjs/throttler';
import { ThrottlerStorageRedisService } from '@nest-lab/throttler-storage-redis';
import Redis from 'ioredis';
import { APP_GUARD, APP_INTERCEPTOR, APP_FILTER } from '@nestjs/core';
import { LoggingInterceptor } from './common/interceptors/logging.interceptor';
import { CorrelationIdInterceptor } from './common/interceptors/correlation-id.interceptor';
import { CorrelationStore } from './common/correlation/correlation.store';
import { LoggerService } from './common/logging/logger.service';
import { HttpExceptionFilter } from './common/filters/http-exception.filter';
import { AppController } from './app.controller';
import { AppService } from './app.service';
import { UsersModule } from './users/users.module';
import { AuthModule } from './auth/auth.module';
import { EventsModule } from './events/events.module';
import { WorkspaceModule } from './workspace/workspace.module';
import { StellarModule } from './stellar/stellar.module';
import { SponsorsModule } from './sponsors/sponsors.module';
import { WalletModule } from './wallet/wallet.module';
import { PaymentsModule } from './payments/payments.module';
import { AuditModule } from './audit/audit.module';
import { HealthModule } from './health/health.module';
import { NotificationModule } from './notifications/notification.module';
import { CurrenciesModule } from './currencies/currencies.module';
import { ExchangeRatesModule } from './exchange-rates/exchange-rates.module';
import { TransactionsModule } from './transactions/transactions.module';
import { TicketsModule } from './tickets/tickets.module';
import { AdminModule } from './admin/admin.module';
import { RegistrationsModule } from './registrations/registrations.module';
import { LoyaltyModule } from './loyalty/loyalty.module';
import { SocialModule } from './social/social.module';
import { AnalyticsModule } from './analytics/analytics.module';
import { InsuranceModule } from './insurance/insurance.module';
import { ReviewsModule } from './reviews/reviews.module';
import { RecommendationsModule } from './recommendations/recommendations.module';
import { VenuesModule } from './venues/venues.module';
import { GamificationModule } from './gamification/gamification.module';
import { SchedulingModule } from './scheduling/scheduling.module';
import { CategoriesModule } from './categories/categories.module';
import { WebhooksModule } from './webhooks/webhooks.module';
import { StreamingModule } from './streaming/streaming.module';
import { DecentralizedStorageModule } from './decentralized-storage/decentralized-storage.module';
import { ChatModule } from './chat/chat.module';
import { AgeVerificationModule } from './age-verification/age-verification.module';
import { TelemetryModule } from './telemetry/telemetry.module';
import { MerchModule } from './merch/merch.module';
import { UpgradeAuctionModule } from './upgrade-auction/upgrade-auction.module';
import { MerchPreorderModule } from './merch-preorder/merch-preorder.module';
import { PrivacyModule } from './privacy/privacy.module';
import { CampaignsModule } from './campaigns/campaigns.module';
import { TicketDesignModule } from './ticket-design/ticket-design.module';
import { ScanAnalyticsModule } from './scan-analytics/scan-analytics.module';
import { TermsOfServiceModule } from './terms-of-service/terms-of-service.module';
import { IdentityModule } from './identity/identity.module';
import { FraudDetectionModule } from './fraud-detection/fraud-detection.module';
import { PassPackagesModule } from './pass-packages/pass-packages.module';
import { PdfTicketsModule } from './pdf-tickets/pdf-tickets.module';
import { BridgeModule } from './bridge/bridge.module';
import { TaxReceiptsModule } from './tax-receipts/tax-receipts.module';
import { TestingModule } from './testing/testing.module';
import { InternalModule } from './common/internal.module';
import { InternalRoutingModule } from './internal/internal.module';
import { RateLimitModule } from './common/rate-limit.module';
import { RedisClientModule } from './common/redis/redis-client.module';
import { REDIS_CLIENT } from './common/redis/redis.provider';
import { buildRedisOptions } from './common/redis/redis-options';
import { RateLimitGuard } from './common/guards/rate-limit.guard';


@Module({
  imports: [
    ConfigModule.forRoot({
      isGlobal: true,
      envFilePath: '.env',
      load: [stellarConfig],
      validationSchema: envValidationSchema,
      validationOptions: { abortEarly: false },
    }),
    RedisClientModule,
    RateLimitModule,

    // ── Redis-backed rate limiting — shared across all instances ──────────────
    ThrottlerModule.forRootAsync({
      imports: [ConfigModule],
      inject: [REDIS_CLIENT],
      useFactory: (redis: Redis) => ({
        throttlers: [
          { name: 'global', ttl: seconds(60), limit: 100 },
        ],
        storage: new ThrottlerStorageRedisService(redis),
      }),
    }),

    // ── Database ──────────────────────────────────────────────────────────────
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        host: config.get<string>('DB_HOST'),
        port: config.get<number>('DB_PORT'),
        username: config.get<string>('DB_USERNAME'),
        password: config.get<string>('DB_PASSWORD'),
        database: config.get<string>('DB_NAME'),
        autoLoadEntities: true,
        synchronize: false,
        logging: config.get<string>('NODE_ENV') === 'development',
      }),
    }),

    // ── Bull / Redis queues ───────────────────────────────────────────────────
    BullModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        redis: buildRedisOptions(config),
      }),
    }),

    // ── Scheduled tasks ───────────────────────────────────────────────────────
    ScheduleModule.forRoot(),
    // ── Feature modules ───────────────────────────────────────────────────────
    UsersModule,
    AuthModule,
    EventsModule,
    StellarModule,
    SponsorsModule,
    WalletModule,
    PaymentsModule,
    AuditModule,
    HealthModule,
    NotificationModule,
    TransactionsModule,
    CurrenciesModule,
    ExchangeRatesModule,
    TicketsModule,
    AdminModule,
    RegistrationsModule,
    LoyaltyModule,
    SocialModule,
    InsuranceModule,
    ReviewsModule,
    RecommendationsModule,
    VenuesModule,
    GamificationModule,
    AnalyticsModule,
    SchedulingModule,
    CategoriesModule,
    WebhooksModule,
    StreamingModule,
    DecentralizedStorageModule,
    ChatModule,
    AgeVerificationModule,
    WorkspaceModule,
    TelemetryModule,
    MerchModule,
    UpgradeAuctionModule,
    MerchPreorderModule,
    PrivacyModule,
    CampaignsModule,
    TicketDesignModule,
    ScanAnalyticsModule,
    TermsOfServiceModule,
    FraudDetectionModule,
    PassPackagesModule,
    BridgeModule,
    TaxReceiptsModule,
    TestingModule,
    InternalModule,
    InternalRoutingModule,
    IdentityModule,
    PdfTicketsModule,
  ],
  controllers: [AppController],
  providers: [
    AppService,
    LoggerService,
    CorrelationStore,
    {
      provide: APP_GUARD,
      useClass: ThrottlerGuard,
    },
    {
      provide: APP_GUARD,
      useClass: RateLimitGuard,
    },
    {
      provide: APP_INTERCEPTOR,
      useClass: CorrelationIdInterceptor,
    },
    {
      provide: APP_INTERCEPTOR,
      useClass: LoggingInterceptor,
    },
    {
      // Honour @Exclude() on entity fields (e.g. User.mfaConfig,
      // passwordHash) so sensitive columns never reach HTTP responses.
      provide: APP_INTERCEPTOR,
      useClass: ClassSerializerInterceptor,
    },
    {
      provide: APP_FILTER,
      useClass: HttpExceptionFilter,
    },
  ],
})
export class AppModule {}
