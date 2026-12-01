package com.taskflow.identity.user;

import com.taskflow.identity.user.exception.UserNotFoundException;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.function.LongSupplier;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

@Service
@Transactional
public class UsageLimiter {

    private final UserRepository userRepository;
    private final Map<Provider, UsagePolicy> policies = new EnumMap<>(Provider.class);

    public UsageLimiter(UserRepository userRepository, List<UsagePolicy> policies) {
        this.userRepository = userRepository;
        for (UsagePolicy policy : policies) {
            this.policies.put(policy.provider(), policy);
        }
    }

    public Provider beforeCreate(Long userId, UsageResource resource, LongSupplier ownedCount) {
        User user = lock(userId);
        policies.get(user.getProvider()).beforeCreate(user, resource, ownedCount);
        return user.getProvider();
    }

    public void beforeMutation(Long userId) {
        User user = lock(userId);
        policies.get(user.getProvider()).beforeMutation(user);
    }

    private User lock(Long userId) {
        return userRepository.findByIdForUpdate(userId).orElseThrow(() -> new UserNotFoundException(userId));
    }
}
