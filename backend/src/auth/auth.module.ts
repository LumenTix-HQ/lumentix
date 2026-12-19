// src/auth/auth.module.ts
import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { JwtModule } from '@nestjs/jwt';
import { PassportModule } from '@nestjs/passport';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { UsersModule } from '../users/users.module';
import { AuthService } from './auth.service';
import { AuthController } from './auth.controller';
import { JwtStrategy } from './strategies/jwt.strategy';
import { GoogleStrategy } from './strategies/google.strategy';
import { LocalStrategy } from './strategies/local.strategy';
import { BruteForceService } from '../common/services/brute-force.service';
import { BruteForceGuard } from '../common/guards/brute-force.guard';
import { PasswordResetToken } from './entities/password-reset-token.entity';
import { RefreshToken } from './entities/refresh-token.entity';
import { WalletChallenge } from './entities/wallet-challenge.entity';
import { RedisModule } from '../redis/redis.module';
import { MailerModule } from '../mailer/mailer.module';
import { AuditModule } from '../audit/audit.module';
import { PasswordResetCleanupTask } from './tasks/password-reset-cleanup.task';
import { MfaModule } from './mfa/mfa.module';
import { MfaController } from './mfa/mfa.controller';
import type { StringValue } from 'ms';

@Module({
  imports: [
    UsersModule,
    TypeOrmModule.forFeature([PasswordResetToken, RefreshToken, WalletChallenge]),
    MailerModule,
    AuditModule,
    RedisModule,
    MfaModule,
    PassportModule,
    ConfigModule,
    JwtModule.registerAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (configService: ConfigService) => ({
        secret: configService.get<string>('JWT_SECRET'),
        signOptions: {
          expiresIn: configService.get<string>(
            'JWT_EXPIRES_IN',
            '7d',
          ) as StringValue,
        },
      }),
    }),
  ],
  providers: [
    AuthService,
    JwtStrategy,
    GoogleStrategy,
    LocalStrategy,
    BruteForceService,
    BruteForceGuard,
    PasswordResetCleanupTask,
  ],
  exports: [BruteForceService, BruteForceGuard],
  controllers: [AuthController, MfaController],
})
export class AuthModule {}