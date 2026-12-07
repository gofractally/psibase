#pragma once

#include <psibase/Memo.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/crypto.hpp>
#include <psio/to_hex.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>
#include <string>
#include <string_view>
#include <vector>

namespace SystemService
{
   struct ServerSpecs
   {
      uint64_t net_bps;
      uint64_t storage_bytes;
      PSIO_REFLECT(ServerSpecs, net_bps, storage_bytes);
   };

   struct NetworkVariables
   {
      uint8_t  block_replay_factor;
      uint64_t per_block_sys_cpu_ns;
      uint64_t obj_storage_bytes;
      uint64_t subj_storage_bytes;
      PSIO_REFLECT(NetworkVariables,
                   block_replay_factor,
                   per_block_sys_cpu_ns,
                   obj_storage_bytes,
                   subj_storage_bytes);
   };

   struct BufferConfig
   {
      uint8_t  threshold_percent;
      uint64_t capacity;
      PSIO_REFLECT(BufferConfig, threshold_percent, capacity);
   };

   /// Virtual Server Service
   ///
   /// This service defines a "virtual server" that represents the subset of a real server that
   /// a node operator dedicates to running their network node. A user then interacts with one
   /// or more virtual servers that are peered together to form a network. The network has
   /// effective specifications that are derived from (and necessarily lower than) the virtual
   /// server specs. The difference in specs comes from various overhead costs incurred by the
   /// management of the network.
   ///
   /// Example diagram:
   ///
   /// .------------------------.  .------------------------.  .------------------------.
   /// |     Actual Server 1    |  |     Actual Server 2    |  |     Actual Server 3    |
   /// |                        |  |                        |  |                        |
   /// |    100 Gbps network    |  |    50 Gbps network     |  |    100 Gbps network    |
   /// |       2 TB disk        |  |       1 TB disk        |  |      300 GB disk       |
   /// |                        |  |                        |  |                        |
   /// | .--------------------. |  | .--------------------. |  | .--------------------. |
   /// | |  Virtual Server 1  | |  | |  Virtual Server 2  | |  | |  Virtual Server 3  | |
   /// | |  10 Gbps network   | |  | |  10 Gbps network   | |  | |  10 Gbps network   | |
   /// | |    100 GB disk     | |  | |    100 GB disk     | |  | |    100 GB disk     | |
   /// | '---------+----------' |  | '---------+----------' |  | '---------+----------' |
   /// '-----------|------------'  '-----------|------------'  '-----------|------------'
   ///             |                           |                           |
   ///             |                           V                           |
   ///             |        .--------------------------------------.       |
   ///             |        |               Network                |       |
   ///             +------->|  .--------------------------------.  |<------+
   ///                      |  |            1 Gbps              |  |
   ///                      |  |    50 GB replicated storage    |  |
   ///                      |  |    50 GB node-local storage    |  |
   ///                      |  '-------------------------------'   |
   ///                      '-------------------^------------------'
   ///                                          |
   ///                                          v
   ///                                    .-----------.
   ///                                    |   User    |
   ///                                    '-----------'
   ///
   /// This service also manages monitoring all of the network's resource consumption, and exposes
   /// an interface that can be used to tune a billing system for rate-limiting per-account resource
   /// consumption. Users can send billing tokens into a "reserve" that can be subsequently redeemed for
   /// resource consumption.
   ///
   /// As physical resources (CPU, disk space, network bandwidth, etc.) are consumed, the
   /// real-time price of the resource is billed to the user's reserved balance. Reserved system
   /// tokens do not equate to any specific resource amounts, since it's dependent upon the spot
   /// price of the consumed resource at the time of consumption.
   ///
   /// Note that this service is unopinionated about how the user gets the billing tokens with
   /// which to pay for the resources. This allows for networks wherein users' billing token
   /// balances are distributed manually by a custodian, as well as networks wherein the
   /// token is distributed by other means (e.g. proof of work, proof of stake, etc.).
   ///
   /// To use:
   /// 1 - Call `init`: Initialize the service. This will derive the network specs using the
   ///     default server specs.
   /// 2 - Call `init_billing`: Initializes the billing system, naming the token (of the
   ///     `tokens` service) that resources are billed in. The specified `fee_receiver`
   ///     will receive all of the fees paid in it for resources by users.
   /// 3 - Call `enable_billing`: When ready, calling this action enables the
   ///     billing system. The caller must have already filled their resource buffer because
   ///     this action is itself billed.
   ///
   /// > Note: typically, step 1 should be called at system boot, and therefore the network should
   /// >       always at least have some server specs and derived network specs.
   ///
   /// After each of the above steps, the billing service will be enabled, and users will be
   /// required to buy resources to transact with the network. Use the other actions in this
   /// service to manage server specs, network variables, and billing parameters, as needed.
   ///
   /// ## Curve under-collateralization
   ///
   /// Capacity limited resources are managed via a constant-product curve that reports the quantity
   /// of reserve tokens required to be held as collateral for the current utilization levels of the
   /// resource.
   ///
   /// This service attempts to balance the required collateral as reported by the state of the curve
   /// with the actual collateral as measured by the token balance of the relay's escrow. The curve for a
   /// capacity-limited resource can be undercollateralized in certain well-defined scenarios (e.g.
   /// consumption before billing is enabled).
   ///
   /// An undercollateralized curve recollateralizes as users free bytes: a free sells bytes
   /// back to the relay, reducing the required reserve. The user's refund is still paid (if
   /// collateral allows), but the fee portion is retained in the curve rather than paid out.
   /// The fee receiver is paid only once the curve is fully collateralized.
   ///
   /// Example disk recollateralization flow diagram (simplified for clarity) for a transaction that
   /// frees bytes:
   ///
   /// ```text
   ///                                                                 Example values:
   ///                                                                 Total collateral: $15
   ///                                                                 Required reserve: $100
   ///
   ///            .---------------.
   ///           (   free bytes    )                                   Total free: $20
   ///            '-------+-------'                                    Required reserve: $80
   ///                    |
   ///                    v
   ///      +--------------------------+
   ///      |  Split gross-refund into |                               Refund: $10
   ///      |  refund + fee            |                               Fee: $10
   ///      +----+----------------+----+
   ///           |                |
   ///           |                v
   ///           |     +-------------------------------+
   ///           |     | Calculate final refund:       |               Final refund:
   ///           |     | min(refund, collateral)       |               min(10, 15) = $10
   ///           |     +-----+-------------+-----------+
   ///           |           |             |
   ///           |           |             v
   ///           |           |      +---------------------------+
   ///           |           |      | Send final refund to user |
   ///           |           |      +---------------------------+
   ///           v           v
   ///      +----------------------------------------------------+
   ///      | Calculate final fee:                               |     Final fee:
   ///      | Final fee can only come from collateral left over  |     min(fee, max(collateral - final refund - required reserve, 0))
   ///      | after the refund and the curve's required reserve. |     min(10, max(15 - 10 - 80, 0)) = $0
   ///      +-----------------+----------------------------------+
   ///                        |
   ///                        v
   ///        +--------------------------------+
   ///        | Send final fee to fee receiver |
   ///        +--------------------------------+
   /// ```
   struct VirtualServer : public psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber("vserver");

      void init();

      /// Initializes the billing system
      ///
      /// Resources are billed in `token`, a token of the `tokens` service: there is
      /// no token of the network's, so the one this service takes is named here.
      /// The fees are collected for `fee_receiver` in an escrow this service holds
      /// for it (`feesAddress`), from which it withdraws to its own balance when it
      /// likes; nothing is asked of it.
      ///
      /// After calling this action, the billing system is NOT yet enabled. The
      /// `enable_billing` action must be called explicitly to enable user billing.
      void init_billing(psibase::AccountNumber fee_receiver, std::uint32_t token);

      /// Get the account that receives all resource billing fees
      std::optional<psibase::AccountNumber> get_fee_receiver();

      /// The `tokens` token resources are billed in; nothing before `init_billing`.
      ///
      /// Buying fuel, for oneself or for anyone else, is a `tokens` transfer of
      /// this token to `fuelAddress(account)`.
      std::optional<std::uint32_t> get_billing_token();

      /// Pays the fees collected since the last payment into the escrow held for the
      /// account they were collected for (`feesAddress`): one `tokens` transfer per
      /// account owed. Anybody may call it. Settling a transaction only adds to what
      /// is owed.
      void pay_fees();

      /// The fees collected for `receiver` and not yet paid into its escrow.
      UserService::Quantity get_fees_owed(psibase::AccountNumber receiver);

      /// The escrow kind, of this service's own, of an account's fuel: what
      /// it has prepaid for resources. (The token service knows nothing of
      /// fuel: this is a trustee's kind like any other.)
      static constexpr std::uint8_t kindFuel = UserService::Tokens::Kind::firstFree + 15;
      /// The escrow type of a named reserve of fuel. Unlike an account's main
      /// fuel, a reserve is not kept when it is empty.
      static constexpr std::uint8_t kindReserve = UserService::Tokens::Kind::firstFree + 16;
      /// The escrow type in which the fees collected for the fee receiver are held.
      static constexpr std::uint8_t kindFees = UserService::Tokens::Kind::firstFree + 17;

      /// Where an account's fuel is: `vserver.<account>.fuel`, or, with a
      /// `subAccount`, the named reserve `vserver.<account>.<kindReserve>.<tag>`,
      /// whose tag is the first 16 bytes of the sha-256 of the name.
      static UserService::TokensAddress fuelAddress(psibase::AccountNumber account,
                                                     std::string_view       subAccount = {})
      {
         if (subAccount.empty())
            return UserService::TokensAddress::held(service, account, kindFuel);
         auto address = UserService::TokensAddress::held(service, account, kindReserve);
         auto hash    = psibase::sha256(subAccount.data(), subAccount.size());
         // The token service reads an all-zero tag as "no tag".
         bool zero = true;
         for (std::size_t i = 0; i < 16; ++i)
            zero = zero && hash[i] == 0;
         if (zero)
            hash[15] = 1;
         address.tag = psio::to_hex(hash.begin(), hash.begin() + 16);
         return address;
      }

      /// Where the fees collected for `feeReceiver` are held until it withdraws
      /// them to its own balance (a `tokens` transfer of its own, of any part).
      static UserService::TokensAddress feesAddress(psibase::AccountNumber feeReceiver)
      {
         return UserService::TokensAddress::held(service, feeReceiver, kindFees);
      }

      /// Set the virtual server specs
      ///
      /// These are effectively the minimum specs that any node that participates
      /// in the network must have available.
      void set_specs(ServerSpecs specs);

      /// These variables change how the network specs are derived from the server
      /// specs.
      ///
      /// The "network specs" are the specifications of the server as perceived by
      /// a user of the network, which is not the same as the specs needed by each
      /// of the actual nodes. Only a subset of the nodes resources are available for
      /// use by users of the network to account for other overhead and system
      /// functionality.
      void set_network_variables(NetworkVariables variables);

      /// Enable the billing system
      void enable_billing();

      /// Returns whether the billing system has been enabled
      bool is_billing_enabled();

      /// Empties the sender's named reserve `sub_account` (`fuelAddress(sender,
      /// sub_account)`) into the sender's main credit: what waits in the
      /// reserve's escrow and what is left of the reserve's credit.
      void del_res_sub(std::string sub_account);

      /// Takes what waits in the fuel escrow the running transaction is billed to
      /// into its credit now (a `tokens` transfer into the escrow earlier in the
      /// same transaction), so that the transaction's CPU limit is raised to
      /// what that fuel affords. Never needed for the purchase to count: when a
      /// transaction costs more than its payer's credit, the escrow is taken
      /// before anything is refused (gofractally/psibase#2408).
      void refresh_res();

      /// Register or update the sender as a resource provider.
      ///
      /// The sender must be an active producer with a non-empty candidate endpoint.
      /// `app` must be a valid app subdomain local to this node (begins with `x-`).
      /// `accepted` must be non-empty. Each currency code is free-form, at most 6
      /// characters, and stored lowercase.
      void reg_res_provider(psibase::AccountNumber app, std::vector<std::string> accepted);

      /// Remove the sender's resource provider registration, if any.
      void unreg_res_provider();

      /// Allows the sender to specify one of their sub-accounts as the billable account for
      /// the current transaction.
      ///
      /// This will only succeed if the sender has already been set by `Transact` to be the
      /// billable account.
      void bill_to_sub(std::string sub_account);

      /// Allows the sender to manage the behavior of client-side tooling with respect to the
      /// automatic management of the sender's resource buffer.
      ///
      /// If `config` is None, the account will use a default configuration
      void conf_buffer(std::optional<BufferConfig> config);

      /// Returns the current cost of a typically sized resource buffer
      UserService::Quantity std_buffer_cost();

      /// Set the network bandwidth pricing thresholds
      ///
      /// Configures the idle and congested thresholds used by the pricing algorithm
      /// for network bandwidth billing. These thresholds are ppm values representing
      /// the fraction of total available bandwidth (e.g. 45_0000 = 45%, 55_0000 = 55%).
      ///
      /// Below the idle threshold, the price of network bandwidth will decrease.
      /// Above the congested threshold, the price of network bandwidth will increase.
      ///
      /// # Arguments
      /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
      /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
      void net_thresholds(uint32_t idle_ppm, uint32_t congested_ppm);

      /// Set the network bandwidth price change rates
      ///
      /// Configures the rate at which the network bandwidth price increases when
      /// congested and decreases when idle.
      ///
      /// # Arguments
      /// * `doubling_time_sec` - Time it takes to double the price when congested
      /// * `halving_time_sec` - Time it takes to halve the price when idle
      void net_rates(uint32_t doubling_time_sec, uint32_t halving_time_sec);

      /// Sets the number of blocks over which to compute the average network usage.
      /// This average usage is compared to the network capacity (every block) to determine
      /// the price of network bandwidth.
      void net_blocks_avg(uint8_t num_blocks);

      /// Sets the size of the billable unit of network bandwidth.
      ///
      /// This unit is also the minimum amount billed for bandwidth in a single transaction.
      void net_min_unit(uint64_t bits);

      /// Returns the current cost (in billing tokens) of consuming the specified amount of network
      /// bandwidth
      UserService::Quantity get_net_cost(uint64_t bytes);

      /// Set the CPU pricing thresholds
      ///
      /// Configures the idle and congested thresholds used by the pricing algorithm
      /// for CPU billing. These thresholds are ppm values representing
      /// the fraction of total available CPU (e.g. 45_0000 = 45%, 55_0000 = 55%).
      ///
      /// Below the idle threshold, the price of CPU will decrease.
      /// Above the congested threshold, the price of CPU will increase.
      ///
      /// # Arguments
      /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
      /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
      void cpu_thresholds(uint32_t idle_ppm, uint32_t congested_ppm);

      /// Set the CPU price change rates
      ///
      /// Configures the rate at which the CPU price increases when
      /// congested and decreases when idle.
      ///
      /// # Arguments
      /// * `doubling_time_sec` - Time it takes to double the price when congested
      /// * `halving_time_sec` - Time it takes to halve the price when idle
      void cpu_rates(uint32_t doubling_time_sec, uint32_t halving_time_sec);

      /// Sets the number of blocks over which to compute the average CPU usage.
      /// This average usage is compared to the network capacity (every block) to determine
      /// the price of CPU.
      void cpu_blocks_avg(uint8_t num_blocks);

      /// Sets the size of the billable unit of CPU time.
      ///
      /// This unit is also the minimum amount billed for CPU in a single transaction.
      void cpu_min_unit(uint64_t ns);

      /// Returns the current cost (in billing tokens) of consuming the specified amount of
      /// CPU time
      UserService::Quantity get_cpu_cost(uint64_t ns);

      /// Reduce the disk-pricing reserve budget by `delta_supply`.
      ///
      /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
      /// relay. Reducing it lowers the spot price of disk.
      void reduce_disk_budget(UserService::Quantity delta_supply);

      /// Returns the current cost of consuming the specified number of bytes
      UserService::Quantity get_disk_cost(uint64_t bytes);

      /// Gets the estimated refund amount for freeing the specified number of bytes
      UserService::Quantity disk_ref_quote(uint64_t bytes);

      /// What storage costs, in force now: the two numbers of what a stored
      /// row is billed as (the chain's `ConfigRow`), `row_overhead + max(key +
      /// value, min_object)`, and the network's refund fee in parts per million
      /// (`set_storage_refund_fee`).
      struct StorageCost
      {
         uint32_t row_overhead;
         uint32_t min_object;
         uint32_t refund_fee_ppm;
         PSIO_REFLECT(StorageCost, row_overhead, min_object, refund_fee_ppm)
      };
      StorageCost get_storage_cost();

      /// Sets the network's refund fee: the share, in parts per million, of the
      /// price of freed storage that the network keeps when a transaction's net
      /// storage is a decrease. From 0 (the whole price is refunded) to 1000000
      /// (nothing is). 500000 until set. The service itself sends this.
      void set_storage_refund_fee(uint32_t ppm);

      /// Called by the system to indicate that the specified user has consumed a
      /// given amount of network bandwidth.
      ///
      /// If billing is enabled, the user will be billed for the consumption of
      /// this resource.
      void useNetSys(psibase::AccountNumber user, uint64_t amount_bytes);

      /// Called by the system to indicate that the specified user has consumed a
      /// given amount of CPU.
      ///
      /// If billing is enabled, the user will be billed for the consumption of
      /// this resource.
      void useCpuSys(psibase::AccountNumber user, uint64_t amount_ns);

      /// The settlement of a transaction, called by `transact` once, at its
      /// end (gofractally/psibase#2437).
      ///
      /// `storage` is what the transaction's own actions stored, as the
      /// node counted it: the payer is charged once for the net of
      /// objective bytes added less removed, on the capacity curve, or
      /// refunded once for a net decrease, less the network's refund fee. The
      /// write-only bytes are recorded and not charged. `system` is what
      /// the system's own bookkeeping stored in the transaction: accounted
      /// on the capacity curve, charged to nobody. A transaction without a
      /// payer (the boot's) has both accounted on the curve alone.
      void finishTx(psibase::StorageUsage storage, psibase::StorageUsage system);

      /// What the system stored after a transaction was settled (a credit
      /// row settlement made, the block's event merkle tree), told by
      /// `transact` when there is a net: accounted on the capacity curve,
      /// charged to nobody.
      void sysStored(psibase::StorageUsage storage);

      UserService::Quantity get_resources(psibase::AccountNumber user);

      /// Whether the current block can hold another transaction
      bool can_push_tx();

      void notifyBlock(psibase::BlockNum block_num);

      /// A notification called before the start of a transaction that specifies the primary
      /// actor responsible for the transaction. Used for any pre-tx initialization.
      void prestartTx(psibase::AccountNumber actor);

      /// This action specifies which account is primarily responsible for
      /// paying the bill for any consumed resources.
      ///
      /// A time limit for the execution of the current tx/query will be set based
      /// on the resources available for the specified account.
      void setBillableAcc(psibase::AccountNumber account);

      /// The settings of prepaid credit (gofractally/psibase#2408), in the
      /// billing token's smallest unit: the credit below which a payer's fuel
      /// escrow is looked at before its transaction runs (`floor`); what an
      /// account pays for each record of its billing in the history
      /// (`history_price`); and what is taken off the bandwidth and CPU charges
      /// of an account that is sent no billing event, in parts per million
      /// (`quiet_discount_ppm`). The service itself sends this.
      void set_billing_params(UserService::Quantity floor,
                              UserService::Quantity history_price,
                              uint32_t              quiet_discount_ppm);

      /// The sender's choice of billing events: 0, a UI event for each
      /// transaction and nothing kept (the default); `billingHistory`, a
      /// history event as well, which the sender pays for; `billingQuiet`, no
      /// event at all.
      void set_billing_events(uint8_t events);

      static constexpr uint8_t billingHistory = 1;
      static constexpr uint8_t billingQuiet   = 2;

      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest                  request,
                                                 std::optional<std::int32_t>           socket,
                                                 std::optional<psibase::AccountNumber> user);

      struct Events
      {
         struct History
         {
            // What one transaction cost `account`, kept for an account that
            // asked for it (`set_billing_events`). Negative `cost`: refunded
            // more than charged.
            void billed(psibase::AccountNumber account,
                        uint8_t                reserve,
                        uint64_t               net_bytes,
                        uint64_t               cpu_ns,
                        int64_t                disk_bytes,
                        uint64_t               net_cost,
                        uint64_t               cpu_cost,
                        int64_t                disk_cost,
                        int64_t                cost,
                        uint64_t               credit,
                        uint64_t               disk_added,
                        uint64_t               disk_removed,
                        uint64_t               write_only_bytes);
            void block_summary(uint32_t net_usage_ppm,
                               uint32_t cpu_usage_ppm,
                               uint32_t disk_usage_ppm);
         };
      };
   };

   PSIO_REFLECT(VirtualServer,
                method(init),
                method(init_billing, fee_receiver, token),
                method(get_fee_receiver),
                method(get_billing_token),
                method(pay_fees),
                method(get_fees_owed, receiver),
                method(set_specs, specs),
                method(set_network_variables, variables),
                method(enable_billing),
                method(is_billing_enabled),
                method(refresh_res),
                method(del_res_sub, attr(sub_account, utf8)),
                method(reg_res_provider, app, attr(accepted, element(utf8))),
                method(unreg_res_provider),
                method(bill_to_sub, attr(sub_account, utf8)),
                method(conf_buffer, config),
                method(std_buffer_cost),
                method(net_thresholds, idle_ppm, congested_ppm),
                method(net_rates, doubling_time_sec, halving_time_sec),
                method(net_blocks_avg, num_blocks),
                method(net_min_unit, bits),
                method(get_net_cost, bytes),
                method(cpu_thresholds, idle_ppm, congested_ppm),
                method(cpu_rates, doubling_time_sec, halving_time_sec),
                method(cpu_blocks_avg, num_blocks),
                method(cpu_min_unit, ns),
                method(get_cpu_cost, ns),
                method(reduce_disk_budget, delta_supply),
                method(get_disk_cost, bytes),
                method(disk_ref_quote, bytes),
                method(get_storage_cost),
                method(set_storage_refund_fee, ppm),
                method(useNetSys, user, amount_bytes),
                method(useCpuSys, user, amount_ns),
                method(finishTx, storage, system),
                method(sysStored, storage),
                method(get_resources, user),
                method(can_push_tx),
                method(notifyBlock, block_num),
                method(prestartTx, actor),
                method(setBillableAcc, account),
                method(set_billing_params, floor, history_price, quiet_discount_ppm),
                method(set_billing_events, events),
                method(serveSys, request, socket, user))

   PSIBASE_REFLECT_HISTORY_EVENTS(
       VirtualServer,
       method(billed,
              account,
              reserve,
              net_bytes,
              cpu_ns,
              disk_bytes,
              net_cost,
              cpu_cost,
              disk_cost,
              cost,
              credit,
              disk_added,
              disk_removed,
              write_only_bytes),
       method(block_summary, net_usage_ppm, cpu_usage_ppm, disk_usage_ppm));

}  // namespace SystemService
