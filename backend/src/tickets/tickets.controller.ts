import {
  Body,
  Controller,
  Get,
  Param,
  Post,
  Query,
  Req,
  UseGuards,
} from '@nestjs/common';
import {
  ApiBearerAuth,
  ApiBody,
  ApiOperation,
  ApiParam,
  ApiQuery,
  ApiResponse,
  ApiTags,
} from '@nestjs/swagger';
import { JwtAuthGuard } from '../auth/guards/jwt-auth.guard';
import { Roles, Role } from '../common/decorators/roles.decorator';
import { RolesGuard } from '../common/guards/roles.guard';
import { AuthenticatedRequest } from '../common/interfaces/authenticated-request.interface';
import { BulkIssueTicketDto } from './dto/bulk-issue-ticket.dto';
import { IssueTicketDto } from './dto/issue-ticket.dto';
import { ConfirmTransferDto } from './dto/confirm-transfer.dto';
import { TransferTicketDto } from './dto/transfer-ticket.dto';
import { BatchTransferDto } from './dto/batch-transfer.dto';
import { TicketEntity } from './entities/ticket.entity';
import { TicketsService } from './tickets.service';
import { SocialService } from '../social/social.service';
import { Logger } from '@nestjs/common';

@ApiTags('Tickets')
@ApiBearerAuth()
@Controller('tickets')
@UseGuards(JwtAuthGuard)
export class TicketsController {
  constructor(
    private readonly ticketsService: TicketsService,
    private readonly socialService: SocialService,
  ) {}

  private async issueAndConvertReferral(dto: IssueTicketDto) {
    const issued = await this.ticketsService.issueTicket(dto.paymentId);
    if (dto.referralCode) {
      try {
        await this.socialService.track_referral_conversion(issued.ownerId, {
          referralCode: dto.referralCode,
          ticketId: issued.ticket.id,
        });
      } catch (err) {
        // A bad referral code must never fail a paid ticket.
        new Logger(TicketsController.name).warn(
          `Referral conversion skipped: ${(err as Error).message}`,
        );
      }
    }
    return issued;
  }

  @Get('me')
  @ApiOperation({
    summary: 'Get my tickets (paginated)',
    description: 'Authenticated. Returns paginated tickets owned by the current user with optional status filter and isExpired flag.',
  })
  @ApiQuery({ name: 'status', required: false, enum: ['valid', 'used', 'refunded', 'expired'] })
  @ApiResponse({ status: 200, description: 'List of tickets with isExpired flag' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  getMyTicketsMe(
    @Req() req: AuthenticatedRequest,
    @Query() paginationDto: any,
  ) {
    return this.ticketsService.findByOwner(req.user.id, paginationDto);
  }

  @Get('my')
  @ApiOperation({
    summary: 'Get my tickets',
    description: 'Authenticated. Returns tickets owned by the current user.',
  })
  @ApiQuery({ name: 'status', required: false, enum: ['valid', 'used', 'refunded', 'expired'] })
  @ApiResponse({ status: 200, description: 'List of tickets' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  getMyTickets(
    @Req() req: AuthenticatedRequest,
    @Query() paginationDto: any,
  ) {
    return this.ticketsService.findByOwner(req.user.id, paginationDto);
  }

  @Post('issue/bulk')
  @UseGuards(RolesGuard)
  @Roles(Role.ADMIN, Role.ORGANIZER)
  @ApiOperation({
    summary: 'Bulk issue tickets',
    description:
      'Authenticated organizer/admin endpoint. Issues tickets for multiple confirmed payments.',
  })
  @ApiResponse({ status: 201, description: 'Bulk issue results' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  @ApiResponse({ status: 403, description: 'Forbidden' })
  bulkIssue(@Body() dto: BulkIssueTicketDto) {
    return this.ticketsService.bulkIssueTickets(dto.paymentIds);
  }

  @Post('issue')
  @ApiOperation({
    summary: 'Issue a ticket',
    description:
      'Authenticated. Issues a ticket for a confirmed payment reference.',
  })
  @ApiResponse({ status: 201, description: 'Ticket issued' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  issue(@Body() dto: IssueTicketDto) {
    return this.issueAndConvertReferral(dto);
  }

  @Get(':id/qr')
  @ApiOperation({
    summary: 'Regenerate ticket QR code',
    description:
      'Authenticated. Regenerates QR code data for a ticket owned by the current user.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 200, description: 'QR code regenerated successfully' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  @ApiResponse({ status: 403, description: 'Forbidden' })
  getQr(@Param('id') id: string, @Req() req: AuthenticatedRequest) {
    return this.ticketsService.regenerateQr(id, req.user.id);
  }

  @Get(':id')
  @ApiOperation({
    summary: 'Get a ticket',
    description:
      'Authenticated. Retrieves a single ticket visible to the current user.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 200, description: 'Ticket found', type: TicketEntity })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  getTicket(@Param('id') id: string, @Req() req: AuthenticatedRequest) {
    return this.ticketsService.findOne(id, req.user.id);
  }

  @Get(':id/provenance')
  @ApiOperation({
    summary: 'Get ticket ownership chain',
    description:
      'Authenticated. Returns the complete chain of ownership for ticket authenticity verification.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 200, description: 'Provenance chain retrieved' })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  getProvenance(@Param('id') id: string) {
    return this.ticketsService.fetch_provenance_chain(id);
  }

  @Get(':id/provenance/timeline')
  @ApiOperation({
    summary: 'Get ticket provenance timeline (HTML)',
    description:
      'Authenticated. Returns an HTML timeline view of ticket ownership history for buyers on secondary market.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 200, description: 'HTML timeline', type: String })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  async getProvenanceTimeline(@Param('id') id: string, @Req() req: any) {
    const html = await this.ticketsService.render_provenance_timeline(id);
    req.res.setHeader('Content-Type', 'text/html');
    return html;
  }

  @Post(':id/transfer')
  @ApiOperation({
    summary: 'Initiate a ticket transfer',
    description:
      'Authenticated. Generates a transaction XDR for the client to sign and submit.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 201, description: 'Transaction XDR created' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 403, description: 'Forbidden' })
  initiateTransfer(
    @Param('id') ticketId: string,
    @Body() dto: TransferTicketDto,
    @Req() req: AuthenticatedRequest,
  ) {
    return this.ticketsService.initiateTransfer(ticketId, req.user.id, dto);
  }

  @Post(':id/transfer/confirm')
  @ApiOperation({
    summary: 'Confirm a ticket transfer',
    description:
      'Authenticated. Verifies the on-chain transaction and updates the ticket ownership.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 201, description: 'Ticket transferred successfully' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 403, description: 'Forbidden' })
  confirmTransfer(
    @Param('id') ticketId: string,
    @Body() dto: ConfirmTransferDto,
    @Req() req: AuthenticatedRequest,
  ) {
    return this.ticketsService.confirmTransfer(ticketId, req.user.id, dto);
  }

  @Post('batch-transfer')
  @ApiOperation({
    summary: 'Batch transfer multiple tickets to different recipients',
    description: 'Allow a single wallet to transfer multiple tickets to different recipients in one transaction.',
  })
  batchTransfer(
    @Body() body: BatchTransferDto,
    @Req() req: AuthenticatedRequest,
  ) {
    return this.ticketsService.batch_transfer_tickets(req.user.id, body.transfers);
  }

  @Post('verify-qr')
  @UseGuards(RolesGuard)
  @Roles(Role.ORGANIZER, Role.ADMIN)
  @ApiOperation({
    summary: 'Verify QR code for physical event check-in',
    description:
      'Authenticated organizer/admin. Scans a ticket QR code, validates signature, and marks the ticket as used.',
  })
  @ApiBody({ schema: { properties: { qrData: { type: 'string', description: 'JSON-encoded QR payload with ticketId and signature' } }, required: ['qrData'] } })
  @ApiResponse({ status: 200, description: 'Ticket checked in successfully with attendee info' })
  @ApiResponse({ status: 400, description: 'Invalid QR data' })
  @ApiResponse({ status: 401, description: 'Unauthorized or invalid signature' })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  verifyQr(
    @Body('qrData') qrData: string,
    @Body('eventId') eventId: string | undefined,
    @Req() req: AuthenticatedRequest,
  ) {
    return this.ticketsService.verifyQrCheckIn(qrData, req.user, eventId);
  }
}

@ApiTags('Tickets')
@Controller('tickets')
export class TicketsPublicController {
  constructor(private readonly ticketsService: TicketsService) {}

  @Get('marketplace')
  @ApiOperation({
    summary: 'Browse marketplace tickets',
    description: 'Public. Returns tickets currently listed for resale.',
  })
  @ApiResponse({ status: 200, description: 'Listed tickets retrieved successfully' })
  getMarketplace() {
    return this.ticketsService.getMarketplace();
  }

  @Get(':id/provenance')
  @ApiOperation({
    summary: 'Get ticket ownership provenance',
    description: 'Publicly returns the ticket NFT ownership chain for authenticity checks.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiResponse({ status: 200, description: 'Ownership provenance chain returned' })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  getProvenance(@Param('id') id: string) {
    return this.ticketsService.fetch_provenance_chain(id);
  }

  @Get(':id/verify-status')
  @ApiOperation({
    summary: 'Verify ticket status',
    description:
      'Public. Validates the provided ticket signature and returns the current ticket validity status.',
  })
  @ApiParam({ name: 'id', description: 'Ticket UUID' })
  @ApiQuery({
    name: 'signature',
    required: true,
    description: 'Signature generated for ticket verification',
  })
  @ApiResponse({ status: 200, description: 'Ticket validity status returned' })
  @ApiResponse({ status: 400, description: 'Bad request' })
  @ApiResponse({ status: 404, description: 'Ticket not found' })
  verifyStatus(
    @Param('id') id: string,
    @Query('signature') signature: string,
  ) {
    return this.ticketsService.getVerifyStatus(id, signature);
  }
}