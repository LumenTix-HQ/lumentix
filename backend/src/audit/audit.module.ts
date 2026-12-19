import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { ScheduleModule } from '@nestjs/schedule';
import { ConfigModule } from '@nestjs/config';
import { AuditLog } from './entities/audit-log.entity';
import { AuditService } from './audit.service';
import { AuditController } from './audit.controller';
import { OrganizerAuditController } from './organizer-audit.controller';
import { Event } from '../events/entities/event.entity';
import { AuditPruningJob } from './jobs/audit-pruning.job';

@Module({
  imports: [
    TypeOrmModule.forFeature([AuditLog, Event]),
    ScheduleModule.forRoot(),
    ConfigModule,
  ],
  controllers: [AuditController, OrganizerAuditController],
  providers: [AuditService, AuditPruningJob],
  exports: [AuditService],
})
export class AuditModule {}