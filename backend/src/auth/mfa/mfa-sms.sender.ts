import { Injectable, Logger } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';

export const MFA_SMS_SENDER = 'MFA_SMS_SENDER';

/** Delivers MFA codes by SMS. Bind a real provider (Twilio, SNS…) to MFA_SMS_SENDER. */
export interface MfaSmsSender {
  send(phoneNumber: string, message: string): Promise<void>;
}

/**
 * Default sender used until an SMS provider is configured. It delivers
 * nothing, so SMS MFA fails closed: without a code nobody can sign in. In
 * development the message is logged so the flow can be exercised locally.
 */
@Injectable()
export class LoggingMfaSmsSender implements MfaSmsSender {
  private readonly logger = new Logger(LoggingMfaSmsSender.name);

  constructor(private readonly configService: ConfigService) {}

  send(phoneNumber: string, message: string): Promise<void> {
    const masked = `***${phoneNumber.slice(-4)}`;
    if (this.configService.get<string>('NODE_ENV') === 'development') {
      this.logger.log(`[dev] SMS to ${masked}: ${message}`);
    } else {
      this.logger.warn(
        `No SMS provider is configured; MFA code for ${masked} was not delivered`,
      );
    }
    return Promise.resolve();
  }
}
