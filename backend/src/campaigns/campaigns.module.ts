import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { CampaignsService } from './campaigns.service';
import { CampaignsController } from './campaigns.controller';
import { EmailCampaign } from './entities/email-campaign.entity';
import { EmailCampaignVariant } from './entities/email-campaign-variant.entity';
import { EmailCampaignRecipient } from './entities/email-campaign-recipient.entity';
import { Event } from '../events/entities/event.entity';
import { TicketEntity } from '../tickets/entities/ticket.entity';
import { User } from '../users/entities/user.entity';
import { MailerModule } from '../mailer/mailer.module';

@Module({
  imports: [
    TypeOrmModule.forFeature([EmailCampaign, EmailCampaignVariant, EmailCampaignRecipient, Event, TicketEntity, User]),
    MailerModule,
  ],
  controllers: [CampaignsController],
  providers: [CampaignsService],
  exports: [CampaignsService],
})
export class CampaignsModule {}
