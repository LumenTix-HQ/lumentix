import {
  Body,
  Controller,
  Delete,
  Get,
  HttpCode,
  HttpStatus,
  Param,
  ParseUUIDPipe,
  Patch,
  Post,
  Query,
  UseGuards,
} from '@nestjs/common';
import {
  ApiBearerAuth,
  ApiOperation,
  ApiParam,
  ApiResponse,
  ApiTags,
} from '@nestjs/swagger';
import { JwtAuthGuard } from '../auth/guards/jwt-auth.guard';
import { BruteForceService } from '../common/services/brute-force.service';
import { ListAdminEventsDto } from './dto/list-admin-events.dto';
import { ListAdminUsersDto } from './dto/list-admin-users.dto';
import { UpdateAdminUserDto } from './dto/update-admin-user.dto';
import { Roles } from '../common/decorators/roles.decorator';
import { RolesGuard } from '../common/guards/roles.guard';
import { AdminService } from './admin.service';
import { PaginationDto } from '../common/pagination/dto/pagination.dto';
import { RoleRequestStatus } from '../users/entities/role-request.entity';
import { UserRole } from '../users/enums/user-role.enum';
import { StellarService } from '../stellar/stellar.service';
import { StellarWebhookService } from '../stellar/stellar-webhook.service';
import { RejectRoleRequestDto } from './dto/reject-role-request.dto';
import { ListAuditLogsDto } from '../audit/dto/list-audit-logs.dto';

@ApiTags('Admin')
@ApiBearerAuth()
@UseGuards(JwtAuthGuard, RolesGuard)
@Roles(UserRole.ADMIN)
@Controller('admin')
@ApiResponse({ status: 401, description: 'Unauthorized' })
@ApiResponse({ status: 403, description: 'Forbidden' })
@ApiResponse({ status: 404, description: 'Admin resource not found' })
export class AdminController {
  constructor(
    private readonly adminService: AdminService,
    private readonly bruteForceService: BruteForceService,
    private readonly stellarService: StellarService,
    private readonly stellarWebhookService: StellarWebhookService,
  ) {}

  // ─── Audit Logs ───────────────────────────────────────────────────────────

  @Get('audit-logs')
  @ApiOperation({
    summary: 'List audit log entries',
    deprecated: true,
    description:
      'Deprecated alias that delegates to the same AuditService query as GET /admin/audit, which is the canonical audit API (search, per-user logs and CSV/JSON export).',
  })
  @ApiResponse({ status: 200, description: 'Audit logs retrieved' })
  listAuditLogs(@Query() dto: ListAuditLogsDto) {
    return this.adminService.listAuditLogs(dto);
  }

  // ─── Stellar Stream Management ────────────────────────────────────────────

  @Post('stellar/reconnect')
  @HttpCode(HttpStatus.OK)
  @ApiOperation({
    summary: 'Manually reconnect the Stellar payment stream',
    description:
      'Admin-only endpoint. Restarts the Horizon SSE stream and resets the ' +
      'consecutive-failure counter. Use after a STELLAR_STREAM_DEAD event.',
  })
  @ApiResponse({ status: 200, description: 'Stream reconnect initiated' })
  @ApiResponse({ status: 401, description: 'Unauthorized' })
  @ApiResponse({ status: 403, description: 'Forbidden' })
  reconnectStellarStream(): { message: string } {
    this.stellarWebhookService.reconnect();
    return { message: 'Stellar stream reconnect initiated' };
  }

  @Patch('security/unlock-ip/:ip')
  @ApiOperation({ summary: 'Unlock an IP address' })
  @ApiParam({ name: 'ip', description: 'Locked IP address' })
  @ApiResponse({ status: 200, description: 'IP unlocked successfully' })
  unlockIp(@Param('ip') ip: string) {
    return this.bruteForceService.unlock(ip);
  }

  @Patch('events/:id/approve')
  @ApiOperation({ summary: 'Approve an event' })
  @ApiResponse({ status: 200, description: 'Event approved successfully' })
  approveEvent(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.approveEvent(id);
  }

  @Patch('events/:id/suspend')
  @ApiOperation({ summary: 'Suspend an event' })
  @ApiResponse({ status: 200, description: 'Event suspended successfully' })
  suspendEvent(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.suspendEvent(id);
  }

  // ── Users ─────────────────────────────────────────────────────────────────

  @Get('users')
  @ApiOperation({ summary: 'List platform users' })
  @ApiResponse({ status: 200, description: 'Users retrieved successfully' })
  listUsers(@Query() dto: ListAdminUsersDto) {
    return this.adminService.listUsers(dto);
  }

  // Declared before `users/:id`: Nest matches routes in declaration order, so
  // `users/search` would otherwise hit `users/:id` and fail its UUID check
  // (Issue #1853).
  @Get('users/search')
  @ApiOperation({ summary: 'Search users (issue #1459)' })
  @ApiResponse({ status: 200, description: 'Users found' })
  search_users(@Query() dto: ListAdminUsersDto) {
    return this.adminService.search_users(dto);
  }

  @Get('users/:id')
  @ApiOperation({ summary: 'Get user details' })
  @ApiResponse({ status: 200, description: 'User retrieved successfully' })
  getUser(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.getUserById(id);
  }

  @Patch('users/:id')
  @ApiOperation({ summary: 'Update user (role, settings)' })
  @ApiResponse({ status: 200, description: 'User updated successfully' })
  updateUser(
    @Param('id', ParseUUIDPipe) id: string,
    @Body() dto: UpdateAdminUserDto,
  ) {
    return this.adminService.updateUser(id, dto);
  }

  @Delete('users/:id')
  @HttpCode(HttpStatus.NO_CONTENT)
  @ApiOperation({ summary: 'Soft-delete a user' })
  @ApiResponse({ status: 204, description: 'User soft-deleted' })
  softDeleteUser(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.softDeleteUser(id);
  }

  @Post('users/:id/restore')
  @ApiOperation({ summary: 'Restore a soft-deleted user' })
  @ApiResponse({ status: 200, description: 'User restored' })
  restoreUser(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.restoreUser(id);
  }

  @Patch('users/:id/unblock')
  @ApiOperation({ summary: 'Unblock a user' })
  @ApiResponse({ status: 200, description: 'User unblocked successfully' })
  unblockUser(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.unblockUser(id);
  }

  @Patch('users/:id/block')
  @ApiOperation({ summary: 'Block a user' })
  @ApiResponse({ status: 200, description: 'User blocked successfully' })
  blockUser(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.blockUser(id);
  }

  @Patch('users/:id/role')
  @ApiOperation({ summary: 'Update user role (issue #1459)' })
  @ApiResponse({ status: 200, description: 'User role updated' })
  update_user_role(
    @Param('id', ParseUUIDPipe) id: string,
    @Body('role') role: UserRole,
  ) {
    return this.adminService.update_user_role(id, role);
  }

  @Patch('users/:id/suspend')
  @ApiOperation({ summary: 'Suspend user account (issue #1459)' })
  @ApiResponse({ status: 200, description: 'User suspended' })
  suspend_user_account(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.suspend_user_account(id);
  }

  // ── Events ────────────────────────────────────────────────────────────────

  @Get('events')
  @ApiOperation({ summary: 'List all events' })
  @ApiResponse({ status: 200, description: 'Events retrieved successfully' })
  listAllEvents(@Query() dto: ListAdminEventsDto) {
    return this.adminService.listAllEvents(dto);
  }

  // ── Role Requests ─────────────────────────────────────────────────────────

  @Get('role-requests')
  @ApiOperation({ summary: 'List role upgrade requests' })
  listRoleRequests(
    @Query() paginationDto: PaginationDto,
    @Query('status') status?: RoleRequestStatus,
  ) {
    return this.adminService.listRoleRequests({ ...paginationDto, status });
  }

  @Patch('role-requests/:id/approve')
  @ApiOperation({ summary: 'Approve role request' })
  approveRoleRequest(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.approveRoleRequest(id);
  }

  @Patch('role-requests/:id/reject')
  @ApiOperation({ summary: 'Reject role request' })
  @ApiResponse({ status: 200, description: 'Role request rejected' })
  @ApiResponse({ status: 409, description: 'Request already processed' })
  rejectRoleRequest(
    @Param('id', ParseUUIDPipe) id: string,
    @Body() dto: RejectRoleRequestDto,
  ) {
    return this.adminService.rejectRoleRequest(id, dto.reason);
  }

  // ── Stellar ───────────────────────────────────────────────────────────────

  @Get('stellar/platform-balance')
  @ApiOperation({ summary: 'Get platform Stellar account balance' })
  getPlatformBalance() {
    return this.stellarService.getPlatformBalanceInfo();
  }

  @Get('stellar/dlq')
  @ApiOperation({
    summary: 'List unmatched Stellar Horizon events',
    description:
      'Admin-only. Returns all events in the dead-letter queue that could not ' +
      'be matched to a pending payment or sponsor contribution.',
  })
  @ApiResponse({ status: 200, description: 'DLQ items retrieved' })
  listStellarDlq() {
    return this.adminService.listStellarDlq();
  }

  @Post('stellar/dlq/:id/retry')
  @HttpCode(HttpStatus.OK)
  @ApiOperation({
    summary: 'Retry a specific dead-lettered Stellar event',
    description:
      'Admin-only. Re-attempts to match the DLQ item to a pending payment or ' +
      'sponsor contribution.',
  })
  @ApiParam({ name: 'id', description: 'DLQ item UUID' })
  @ApiResponse({ status: 200, description: 'DLQ item requeued' })
  @ApiResponse({ status: 404, description: 'DLQ item not found' })
  retryStellarDlqItem(@Param('id', ParseUUIDPipe) id: string) {
    return this.adminService.retryStellarDlqItem(id);
  }
}
