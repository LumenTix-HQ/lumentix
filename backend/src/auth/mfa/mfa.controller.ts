import {
  Body,
  Controller,
  Get,
  HttpCode,
  HttpStatus,
  Post,
  Req,
  UseGuards,
} from '@nestjs/common';
import {
  ApiBearerAuth,
  ApiOperation,
  ApiResponse,
  ApiTags,
} from '@nestjs/swagger';
import { Throttle } from '@nestjs/throttler';
import { MfaService } from './mfa.service';
import { AuthService } from '../auth.service';
import { JwtAuthGuard } from '../guards/jwt-auth.guard';
import { BruteForceGuard } from '../../common/guards/brute-force.guard';
import { Roles, Role } from '../../common/decorators/roles.decorator';
import { RolesGuard } from '../../common/guards/roles.guard';
import { AuthenticatedRequest } from '../../common/interfaces/authenticated-request.interface';
import { AuditService } from '../../audit/audit.service';
import { AuditAction } from '../../audit/entities/audit-log.entity';
import { MfaCodeDto } from './dto/mfa-code.dto';
import { EnableSmsMfaDto } from './dto/enable-sms-mfa.dto';
import { VerifyMfaLoginDto } from './dto/verify-mfa-login.dto';

@ApiTags('MFA')
@Controller('auth/mfa')
export class MfaController {
  constructor(
    private readonly mfaService: MfaService,
    private readonly authService: AuthService,
    private readonly auditService: AuditService,
  ) {}

  @Post('enable-totp/init')
  @UseGuards(JwtAuthGuard, RolesGuard)
  @Roles(Role.ORGANIZER, Role.ADMIN)
  @ApiBearerAuth()
  @ApiOperation({
    summary: 'Start TOTP enrolment',
    description:
      'Returns the secret and a QR code for an authenticator app. The secret is shown only here.',
  })
  @ApiResponse({ status: 201, description: 'TOTP secret and QR code' })
  async initiateTotpSetup(@Req() req: AuthenticatedRequest) {
    return this.mfaService.initiateTotpSetup(req.user.id);
  }

  @Post('enable-totp/verify')
  @UseGuards(JwtAuthGuard, RolesGuard)
  @Roles(Role.ORGANIZER, Role.ADMIN)
  @Throttle({ default: { limit: 5, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Confirm TOTP enrolment and enable MFA' })
  @ApiResponse({
    status: 200,
    description:
      'MFA enabled. Returns backup codes (shown once) and an MFA-verified session; older sessions are revoked.',
  })
  async enableTotpMfa(
    @Req() req: AuthenticatedRequest,
    @Body() dto: MfaCodeDto,
  ) {
    return this.enableMfa(req.user.id, dto.code);
  }

  @Post('enable-sms')
  @UseGuards(JwtAuthGuard, RolesGuard)
  @Roles(Role.ORGANIZER, Role.ADMIN)
  @Throttle({ default: { limit: 3, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Start SMS enrolment and send a code' })
  @ApiResponse({ status: 200, description: 'Verification code sent' })
  async initiateSmsSetup(
    @Req() req: AuthenticatedRequest,
    @Body() dto: EnableSmsMfaDto,
  ) {
    return this.mfaService.initiateSmsSetup(req.user.id, dto.phoneNumber);
  }

  @Post('enable-sms/verify')
  @UseGuards(JwtAuthGuard, RolesGuard)
  @Roles(Role.ORGANIZER, Role.ADMIN)
  @Throttle({ default: { limit: 5, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Confirm SMS enrolment and enable MFA' })
  @ApiResponse({
    status: 200,
    description:
      'MFA enabled. Returns backup codes (shown once) and an MFA-verified session; older sessions are revoked.',
  })
  async enableSmsMfa(
    @Req() req: AuthenticatedRequest,
    @Body() dto: MfaCodeDto,
  ) {
    return this.enableMfa(req.user.id, dto.code);
  }

  @Post('verify-token')
  @UseGuards(BruteForceGuard)
  @Throttle({ default: { limit: 10, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiOperation({
    summary: 'Complete an MFA login',
    description:
      'Exchanges the mfa_token returned by POST /auth/login and a TOTP, SMS or backup code for access and refresh tokens.',
  })
  @ApiResponse({ status: 200, description: 'JWT tokens' })
  @ApiResponse({ status: 401, description: 'Invalid challenge or code' })
  async verifyMfaToken(@Body() dto: VerifyMfaLoginDto, @Req() req: any) {
    return this.authService.verifyMfaLogin(
      dto.mfaToken,
      dto.code,
      this.getIp(req),
    );
  }

  @Get('status')
  @UseGuards(JwtAuthGuard)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Get MFA status' })
  @ApiResponse({ status: 200, description: 'Current MFA status' })
  async getMfaStatus(@Req() req: AuthenticatedRequest) {
    return this.mfaService.getMfaStatus(req.user.id);
  }

  @Post('regenerate-backup-codes')
  @UseGuards(JwtAuthGuard)
  @Throttle({ default: { limit: 5, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Replace backup codes (requires a current code)' })
  @ApiResponse({ status: 200, description: 'New backup codes' })
  async regenerateBackupCodes(
    @Req() req: AuthenticatedRequest,
    @Body() dto: MfaCodeDto,
  ) {
    const backupCodes = await this.mfaService.regenerateBackupCodes(
      req.user.id,
      dto.code,
    );
    await this.auditService.log({
      action: AuditAction.MFA_BACKUP_CODES_REGENERATED,
      userId: req.user.id,
      resourceId: req.user.id,
    });
    return { backupCodes };
  }

  @Post('disable')
  @UseGuards(JwtAuthGuard)
  @Throttle({ default: { limit: 5, ttl: 60000 } })
  @HttpCode(HttpStatus.OK)
  @ApiBearerAuth()
  @ApiOperation({ summary: 'Disable MFA (requires a current code)' })
  @ApiResponse({ status: 200, description: 'MFA disabled' })
  @ApiResponse({ status: 401, description: 'Invalid MFA code' })
  async disableMfa(@Req() req: AuthenticatedRequest, @Body() dto: MfaCodeDto) {
    await this.mfaService.disableMfa(req.user.id, dto.code);
    await this.auditService.log({
      action: AuditAction.MFA_DISABLED,
      userId: req.user.id,
      resourceId: req.user.id,
    });
    return { message: 'MFA disabled successfully' };
  }

  private async enableMfa(userId: string, code: string) {
    const { method, backupCodes } = await this.mfaService.enableMfa(
      userId,
      code,
    );
    const tokens = await this.authService.startMfaVerifiedSession(userId);
    await this.auditService.log({
      action: AuditAction.MFA_ENABLED,
      userId,
      resourceId: userId,
      meta: { method },
    });
    return { method, backupCodes, ...tokens };
  }

  private getIp(request: any): string {
    const forwarded = request?.headers?.['x-forwarded-for'];
    if (typeof forwarded === 'string' && forwarded.trim()) {
      return forwarded.split(',')[0].trim();
    }
    return String(
      request?.ip ?? request?.connection?.remoteAddress ?? '',
    ).trim();
  }
}
