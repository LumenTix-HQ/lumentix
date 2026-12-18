import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { User } from '../../users/entities/user.entity';
import { EncryptionModule } from '../../common/encryption/encryption.module';
import { MfaService } from './mfa.service';
import { LoggingMfaSmsSender, MFA_SMS_SENDER } from './mfa-sms.sender';

/**
 * MFA domain logic. The HTTP endpoints (MfaController) are registered by
 * AuthModule because completing an MFA login issues auth tokens.
 */
@Module({
  imports: [TypeOrmModule.forFeature([User]), EncryptionModule, ConfigModule],
  providers: [
    MfaService,
    { provide: MFA_SMS_SENDER, useClass: LoggingMfaSmsSender },
  ],
  exports: [MfaService],
})
export class MfaModule {}
